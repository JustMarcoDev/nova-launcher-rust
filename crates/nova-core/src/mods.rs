//! Buscador de Modrinth y gestor de mods de cada instancia.
use crate::bail;
use crate::datos::{self, nombre_archivo, Huella};
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::instancias::archivo_principal;
use crate::{candado, red, Core};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const API: &str = "https://api.modrinth.com/v2";
const DIA: u64 = 86_400_000;

#[derive(Default)]
pub struct Memoria {
    /// (ruta, tamaño, fecha) → SHA-1, para no volver a leer los mismos archivos.
    huellas: Mutex<HashMap<(PathBuf, u64, u64), String>>,
    proyectos: Mutex<HashMap<String, String>>,
    busquedas: Mutex<HashMap<String, (Instant, Value)>>,
    revision: Mutex<()>,
}

pub struct Jar {
    pub file: String,
    pub activo: bool,
    pub size: u64,
    pub sha1: String,
    pub fecha: u64,
}

fn es_mod(f: &str) -> Option<bool> {
    let f = f.to_lowercase();
    if f.ends_with(".jar") { Some(true) } else if f.ends_with(".jar.disabled") { Some(false) } else { None }
}
fn sin_disabled(f: &str) -> &str {
    if f.to_lowercase().ends_with(".disabled") { &f[..f.len() - 9] } else { f }
}
fn llano(s: &str) -> String {
    s.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect()
}
fn textos(v: &Value) -> Vec<&str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}
fn nombre_ld(l: &str) -> &str {
    match l { "fabric" => "Fabric", "forge" => "Forge", "neoforge" => "NeoForge", "quilt" => "Quilt", x => x }
}

impl Core {
    fn dir_mods(&self, id: &str) -> Result<PathBuf> {
        self.instancia(id)?;
        Ok(self.dir_ins(id).join("mods"))
    }
    fn archivo_mod(&self, id: &str, f: &str) -> Result<PathBuf> {
        let f = nombre_archivo(f)?;
        if es_mod(&f).is_none() {
            bail!("Archivo no válido");
        }
        Ok(self.dir_mods(id)?.join(f))
    }
    fn sha1(&self, p: &Path, tam: u64, fecha: u64) -> Result<String> {
        let k = (p.to_path_buf(), tam, fecha);
        if let Some(h) = candado(&self.mods_cache.huellas).get(&k) {
            return Ok(h.clone());
        }
        let h = datos::huella_archivo::<sha1::Sha1>(p)?;
        candado(&self.mods_cache.huellas).insert(k, h.clone());
        Ok(h)
    }
    fn leer_archivos(&self, d: &Path, vale: impl Fn(&str) -> bool) -> Vec<Jar> {
        let mut o: Vec<Jar> = datos::nombres(d).into_iter().filter(|f| vale(f)).filter_map(|f| {
            let p = d.join(&f);
            let m = std::fs::metadata(&p).ok().filter(|m| m.is_file())?;
            let fecha = datos::mtime_ms(&p);
            Some(Jar { activo: es_mod(&f).unwrap_or(true), size: m.len(), sha1: self.sha1(&p, m.len(), fecha).ok()?, fecha, file: f })
        }).collect();
        o.sort_by_key(|x| x.file.to_lowercase());
        o
    }
    pub fn mods(&self, id: &str) -> Result<Vec<Jar>> {
        Ok(self.leer_archivos(&self.dir_mods(id)?, |f| es_mod(f).is_some()))
    }
    pub fn mods_json(&self, id: &str) -> Result<Value> {
        Ok(json!(self.mods(id)?.iter().map(|m| json!({"file": m.file, "enabled": m.activo, "size": m.size, "sha1": m.sha1})).collect::<Vec<_>>()))
    }

    /// Búsqueda en Modrinth, recordada 10 minutos.
    pub fn buscar_mods(&self, u: &str, nueva: bool) -> Result<Value> {
        if !u.starts_with("https://api.modrinth.com/v2/search?") {
            bail!("Búsqueda no válida");
        }
        let vigente = |t: &Instant| t.elapsed() < Duration::from_secs(600);
        if !nueva {
            if let Some((_, v)) = candado(&self.mods_cache.busquedas).get(u).filter(|x| vigente(&x.0)) {
                return Ok(v.clone());
            }
        }
        let v = self.red.json(u)?;
        let mut m = candado(&self.mods_cache.busquedas);
        m.retain(|_, x| vigente(&x.0));
        if m.len() >= 80 {
            if let Some(k) = m.iter().min_by_key(|x| x.1 .0).map(|x| x.0.clone()) {
                m.remove(&k);
            }
        }
        m.insert(u.into(), (Instant::now(), v.clone()));
        Ok(v)
    }

    /// Instala un archivo elegido en el catálogo.
    pub fn instalar_archivo(&self, o: &Value) -> Result<()> {
        let t = |k: &str| o[k].as_str().unwrap_or("");
        let sub = ["shaderpacks", "resourcepacks"].into_iter().find(|x| *x == t("dir")).unwrap_or("mods");
        let id = t("inst");
        if id.is_empty() {
            bail!("Elige primero una instancia");
        }
        self.instancia(id)?;
        red::descarga_permitida(t("url"))?;
        let n = nombre_archivo(t("name"))?;
        if !n.to_lowercase().ends_with(if sub == "mods" { ".jar" } else { ".zip" }) {
            bail!("Este tipo de archivo no se puede instalar aquí");
        }
        self.bajar(t("url"), &self.dir_ins(id).join(sub).join(&n), Opc::con(Huella::de(o["sha1"].as_str(), o["sha512"].as_str())))
            .map(|_| ()).map_err(|e| self.con_informe("mod", e, "descargar el archivo", &[("Qué se intentaba", &format!("Instalar {n} en {sub}")), ("Dirección", t("url")), ("Instancia", id)]))
    }

    fn versiones_de(&self, hashes: &[String]) -> Result<Value> {
        self.red.post(&format!("{API}/version_files"), &json!({"hashes": hashes, "algorithm": "sha1"}))
    }
    fn proyectos_de(&self, ids: &[String]) -> Result<Vec<Value>> {
        let mut o = vec![];
        for p in ids.chunks(80) {
            let l: Vec<&str> = p.iter().map(String::as_str).collect();
            o.extend(self.red.json(&format!("{API}/projects?ids={}", red::lista_url(&l)))?.as_array().cloned().unwrap_or_default());
        }
        Ok(o)
    }

    /// Nombre de cada mod y si hay una versión más nueva para esta instancia.
    pub fn buscar_actualizaciones(&self, id: &str, hashes: &Value) -> Result<Value> {
        let i = self.instancia(id)?;
        let hs: Vec<String> = textos(hashes).into_iter().map(String::from).collect::<HashSet<_>>().into_iter().take(1000).collect();
        if hs.is_empty() {
            return Ok(json!({}));
        }
        let act = self.versiones_de(&hs)?;
        let ld = i["ld"].as_str().unwrap_or("Vanilla").to_lowercase();
        let lds = if ld == "vanilla" { json!(["fabric", "forge", "neoforge", "quilt"]) } else { json!([ld]) };
        let nuevas = self.red.post(&format!("{API}/version_files/update"), &json!({"hashes": hs, "algorithm": "sha1", "loaders": lds, "game_versions": [i["mc"]]})).unwrap_or(Value::Null);
        let ids: Vec<String> = act.as_object().into_iter().flatten().filter_map(|(_, v)| v["project_id"].as_str()).map(String::from).collect::<HashSet<_>>().into_iter().collect();
        let pr: HashMap<String, Value> = self.proyectos_de(&ids).unwrap_or_default().into_iter().map(|p| (p["id"].as_str().unwrap_or("").to_string(), p)).collect();
        let mut o = Map::new();
        for h in &hs {
            let v = &act[h];
            if !v.is_object() {
                continue;
            }
            let p = pr.get(v["project_id"].as_str().unwrap_or("")).unwrap_or(&Value::Null);
            let n = &nuevas[h];
            let up = archivo_principal(n).filter(|_| n["id"] != v["id"]).map(|f| json!({"ver": n["version_number"], "url": f["url"], "filename": f["filename"], "sha1": f["hashes"]["sha1"], "sha512": f["hashes"]["sha512"]}));
            o.insert(h.clone(), json!({"title": p["title"].as_str().unwrap_or(""), "icon": p["icon_url"].as_str().unwrap_or(""), "ver": v["version_number"], "update": up}));
        }
        Ok(Value::Object(o))
    }

    /// Proyectos y archivos que ya hay, para marcar «ya instalado» en el catálogo.
    pub fn proyectos_instalados(&self, id: &str, dir: &str) -> Result<Value> {
        let l = if ["shaderpacks", "resourcepacks"].contains(&dir) {
            self.instancia(id)?;
            self.leer_archivos(&self.dir_ins(id).join(dir), |f| f.to_lowercase().ends_with(".zip"))
        } else {
            self.mods(id)?
        };
        let faltan: Vec<String> = { let c = candado(&self.mods_cache.proyectos); l.iter().map(|m| m.sha1.clone()).filter(|h| !c.contains_key(h)).collect() };
        for p in faltan.chunks(400) {
            if let Ok(r) = self.versiones_de(p) {
                let mut c = candado(&self.mods_cache.proyectos);
                for h in p {
                    c.insert(h.clone(), r[h]["project_id"].as_str().unwrap_or("").into());
                }
            }
        }
        let c = candado(&self.mods_cache.proyectos);
        let ids: HashSet<&String> = l.iter().filter_map(|m| c.get(&m.sha1)).filter(|x| !x.is_empty()).collect();
        Ok(json!({"ids": ids, "files": l.iter().map(|m| sin_disabled(&m.file).to_lowercase()).collect::<Vec<_>>()}))
    }

    pub fn alternar_mod(&self, id: &str, f: &str) -> Result<String> {
        let p = self.archivo_mod(id, f)?;
        let f = nombre_archivo(f)?;
        let n = if es_mod(&f) == Some(true) { format!("{f}.disabled") } else { sin_disabled(&f).to_string() };
        let d = p.with_file_name(&n);
        if d.exists() {
            bail!("Ya existe un archivo con ese nombre");
        }
        datos::mover(&p, &d)?;
        Ok(n)
    }
    pub fn quitar_mod(&self, id: &str, f: &str) -> Result<()> {
        datos::borrar(&self.archivo_mod(id, f)?)
    }
    pub fn actualizar_mod(&self, o: &Value) -> Result<String> {
        let t = |k: &str| o[k].as_str().unwrap_or("");
        red::descarga_permitida(t("url"))?;
        let viejo = self.archivo_mod(t("id"), t("file"))?;
        let mut n = nombre_archivo(t("filename"))?;
        if es_mod(&n) != Some(true) {
            bail!("Archivo no válido");
        }
        if es_mod(t("file")) == Some(false) {
            n += ".disabled";
        }
        let nuevo = viejo.with_file_name(&n);
        self.bajar(t("url"), &nuevo, Opc::con(Huella::de(o["sha1"].as_str(), o["sha512"].as_str())))?;
        if nuevo.to_string_lossy().to_lowercase() != viejo.to_string_lossy().to_lowercase() {
            datos::borrar(&viejo)?;
        }
        Ok(n)
    }
    pub fn anadir_mods(&self, id: &str) -> Result<usize> {
        let d = self.dir_mods(id)?;
        let l = self.host.elegir_archivos("Añadir mods", true, "Mods (.jar)", &["jar"]);
        std::fs::create_dir_all(&d)?;
        for f in &l {
            if let Some(n) = f.file_name() {
                std::fs::copy(f, d.join(n))?;
            }
        }
        Ok(l.len())
    }
    pub fn tiene_mods(&self, id: &str, nombres: &Value) -> Result<Value> {
        self.instancia(id)?;
        let l = self.jars(id);
        Ok(Value::Object(textos(nombres).into_iter().map(|n| (n.to_string(), json!(l.iter().any(|f| f.contains(&n.to_lowercase()))))).collect()))
    }

    /// Instala proyectos de Modrinth con lo que necesitan. Devuelve los que no se pudieron.
    pub fn instalar_proyectos(&self, ins: &Value, proyectos: &[String]) -> Result<Vec<String>> {
        let ld = ins["ld"].as_str().unwrap_or("").to_lowercase();
        if !["fabric", "forge", "neoforge"].contains(&ld.as_str()) {
            bail!("Elige Fabric, Forge o NeoForge");
        }
        let mc = ins["mc"].as_str().unwrap_or("");
        let dir = self.dir_ins(ins["id"].as_str().unwrap_or("x")).join("mods");
        let hechos = Mutex::new(HashSet::<String>::new());
        let instalar = |p: &str| -> Result<Vec<String>> {
            if !candado(&hechos).insert(p.into()) {
                return Ok(vec![]);
            }
            let v = self.red.json(&format!("{API}/project/{}/version?game_versions={}&loaders={}", red::cod(p), red::lista_url(&[mc]), red::lista_url(&[&ld])))?;
            if !v[0].is_object() {
                bail!("sin versión para {mc}");
            }
            // el mismo proyecto puede pedirse por nombre y por id
            let pid = v[0]["project_id"].as_str().unwrap_or("").to_string();
            if pid != p && !candado(&hechos).insert(pid) {
                return Ok(vec![]);
            }
            self.bajar_version(&v[0], &dir)?;
            Ok(v[0]["dependencies"].as_array().into_iter().flatten().filter(|d| d["dependency_type"] == "required").filter_map(|d| d["project_id"].as_str()).map(String::from).collect())
        };
        let (n, fallos, total) = (AtomicU64::new(0), Mutex::new(vec![]), proyectos.len() as u64);
        let r = self.repartir(proyectos, 3, |_| 0, |p| {
            match instalar(p) {
                Ok(dep) => for d in dep {
                    if let Err(e) = instalar(&d) {
                        if e.cancelado { return Err(e); }
                    }
                },
                Err(e) if e.cancelado => return Err(e),
                Err(_) => candado(&fallos).push(p.clone()),
            }
            self.progreso(n.fetch_add(1, Relaxed) + 1, total);
            Ok(())
        });
        self.progreso(0, 0);
        r?;
        let f = std::mem::take(&mut *candado(&fallos));
        Ok(f)
    }

    // ---- Revisión antes de jugar ----

    /// Avisa de mods de otro cargador o versión, incompatibles entre sí y dependencias que faltan, según Modrinth.
    pub fn revisar_mods(&self, id: &str) -> Result<Value> {
        let nada = |p: &str| Ok(json!({"skipped": p, "problems": [], "missing": []}));
        if self.cfg()["modCheck"] == false {
            return nada("off");
        }
        let i = self.instancia(id)?;
        let ld = i["ld"].as_str().unwrap_or("").to_lowercase();
        if !["fabric", "forge", "neoforge"].contains(&ld.as_str()) {
            return nada("vanilla");
        }
        let l: Vec<Jar> = self.mods(id)?.into_iter().filter(|m| m.activo).collect();
        if l.is_empty() {
            return nada("nomods");
        }
        self.estado("Revisando los mods…");
        let _g = candado(&self.mods_cache.revision);
        let f = self.root.join("cache").join("modcheck.json");
        let mut c = datos::leer_json(&f).filter(|c| c["v"] == 1 && c["h"].is_object() && c["p"].is_object()).unwrap_or(json!({"v": 1, "h": {}, "p": {}}));
        let t = datos::ahora_ms();
        let edad = |v: &Value| v["t"].as_u64().map_or(u64::MAX, |x| t.saturating_sub(x));
        let mut sin_red = false;
        let piden: Vec<String> = l.iter().map(|m| m.sha1.clone()).filter(|h| edad(&c["h"][h]) > if c["h"][h]["d"].is_object() { 7 * DIA } else { DIA }).collect::<HashSet<_>>().into_iter().collect();
        if !piden.is_empty() {
            match self.versiones_de(&piden) {
                Ok(r) => for h in &piden {
                    let v = &r[h];
                    let d = if v.is_object() {
                        let dp: Vec<Value> = v["dependencies"].as_array().into_iter().flatten().filter(|d| d["project_id"].is_string() && (d["dependency_type"] == "required" || d["dependency_type"] == "incompatible")).map(|d| json!([d["project_id"], d["dependency_type"]])).collect();
                        json!({"p": v["project_id"], "g": v["game_versions"], "l": v["loaders"], "dp": dp})
                    } else {
                        Value::Null
                    };
                    c["h"][h] = json!({"t": t, "d": d});
                },
                Err(_) => sin_red = true,
            }
        }
        let conocidos: Vec<(&Jar, Value)> = l.iter().map(|m| (m, c["h"][&m.sha1]["d"].clone())).filter(|x| x.1.is_object()).collect();
        if conocidos.is_empty() {
            return nada(if sin_red { "offline" } else { "unknown" });
        }
        let pids: Vec<String> = conocidos.iter().flat_map(|(_, d)| d["dp"].as_array().into_iter().flatten().map(|x| &x[0]).chain([&d["p"]]).filter_map(Value::as_str).map(String::from).collect::<Vec<_>>()).collect::<HashSet<_>>().into_iter().filter(|p| edad(&c["p"][p]) > 7 * DIA).collect();
        if !pids.is_empty() && !sin_red {
            match self.proyectos_de(&pids) {
                Ok(r) => for p in r {
                    if let Some(id) = p["id"].as_str() {
                        c["p"][id] = json!({"t": t, "n": p["title"], "s": p["slug"]});
                    }
                },
                Err(_) => sin_red = true,
            }
        }
        for k in ["h", "p"] {
            if let Some(o) = c[k].as_object_mut() {
                o.retain(|_, v| edad(v) < 30 * DIA);
            }
        }
        let _ = datos::guardar_json(&f, &c);
        let mut r = problemas(&l, &conocidos, &c["p"], &ld, i["mc"].as_str().unwrap_or(""));
        r["offline"] = json!(sin_red);
        r["checked"] = json!(conocidos.len());
        r["unknown"] = json!(l.len() - conocidos.len());
        Ok(r)
    }

    // ---- Arrastrar y soltar ----

    pub fn mirar_soltados(&self, l: &Value) -> Value {
        json!(textos(l).into_iter().take(20).map(Path::new).filter(|p| p.is_file()).map(|p| json!({"path": p.to_string_lossy(), "name": p.file_name().unwrap_or_default().to_string_lossy(), "size": datos::tamano(p), "kind": tipo_de(p)})).collect::<Vec<_>>())
    }
    pub fn instalar_soltado(&self, f: &str, kind: &str, inst: &str) -> Result<Value> {
        let p = Path::new(f);
        if !p.is_file() {
            bail!("Archivo no encontrado");
        }
        let (sub, ext) = match kind {
            "mod" => ("mods", "jar"),
            "shader" => ("shaderpacks", "zip"),
            "resource" => ("resourcepacks", "zip"),
            "modpack" | "instance" => {
                let r = self.importar_archivo(p)?;
                return Ok(json!({"kind": kind, "name": r["ins"]["name"], "failed": r["failed"]}));
            }
            "world" => bail!("Los mundos todavía no se pueden importar en esta versión"),
            _ => bail!("Tipo no reconocido"),
        };
        if !f.to_lowercase().ends_with(&format!(".{ext}")) {
            bail!("Este tipo necesita un archivo .{ext}");
        }
        let i = self.instancia(inst)?;
        let d = self.dir_ins(inst).join(sub);
        std::fs::create_dir_all(&d)?;
        let base = nombre_archivo(f)?;
        let (mut n, mut k) = (base.clone(), 2);
        while d.join(&n).exists() {
            n = format!("{} ({k}).{ext}", &base[..base.len() - ext.len() - 1]);
            k += 1;
        }
        std::fs::copy(p, d.join(&n))?;
        Ok(json!({"kind": kind, "name": n, "inst": i["name"]}))
    }
}

/// Reconoce qué es un archivo por su contenido.
fn tipo_de(p: &Path) -> &'static str {
    match p.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
        "jar" => return "mod",
        "mrpack" => return "modpack",
        "zip" => {}
        _ => return "unknown",
    }
    let Some(z) = std::fs::File::open(p).ok().and_then(|f| zip::ZipArchive::new(std::io::BufReader::new(f)).ok()) else { return "unknown" };
    let l: Vec<String> = z.file_names().map(|x| x.replace('\\', "/")).collect();
    // `n` a lo sumo `prof` carpetas por debajo de la raíz
    let esta = |n: &str, prof: usize| l.iter().any(|x| (x == n || x.ends_with(&format!("/{n}"))) && x.matches('/').count() <= prof);
    let carpeta = |n: &str| l.iter().any(|x| x.split('/').take(2).any(|y| y == n) && x.contains('/'));
    if esta("modrinth.index.json", 1) {
        "modpack"
    } else if esta("nova-instance.json", 1) {
        "instance"
    } else if esta("level.dat", 2) {
        "world"
    } else if esta("pack.mcmeta", 1) {
        "resource"
    } else if carpeta("shaders") {
        "shader"
    } else if carpeta("assets") {
        "resource"
    } else {
        "unknown"
    }
}

/// Parte pura de la revisión: `d` = datos de Modrinth de cada mod, `pr` = nombres de los proyectos.
fn problemas(todos: &[Jar], l: &[(&Jar, Value)], pr: &Value, ld: &str, mc: &str) -> Value {
    let titulo = |p: &str| pr[p]["n"].as_str().unwrap_or("").to_string();
    let pid = |d: &Value| d["p"].as_str().unwrap_or("").to_string();
    let nom = |m: &Jar, d: &Value| Some(titulo(&pid(d))).filter(|t| !t.is_empty()).unwrap_or_else(|| m.file.trim_end_matches(".jar").into());
    let mut por: HashMap<String, usize> = HashMap::new();
    for (k, x) in l.iter().enumerate() {
        por.entry(pid(&x.1)).or_insert(k);
    }
    let mut out = vec![];
    let mut mal: HashSet<&str> = HashSet::new();
    for (m, d) in l {
        let lds: Vec<&str> = textos(&d["l"]).into_iter().filter(|x| ["fabric", "forge", "neoforge", "quilt"].contains(x)).collect();
        let g = textos(&d["g"]);
        if !lds.is_empty() && !lds.contains(&ld) {
            out.push(json!({"t": "loader", "file": m.file, "name": nom(m, d), "has": lds.iter().map(|x| nombre_ld(x)).collect::<Vec<_>>().join(" / "), "ld": nombre_ld(ld)}));
            mal.insert(&m.file);
        } else if !g.is_empty() && !g.contains(&mc) {
            let e = g.iter().rev().find(|x| x.chars().all(|c| c.is_ascii_digit() || c == '.')).or(g.last()).copied().unwrap_or("");
            out.push(json!({"t": "mc", "file": m.file, "name": nom(m, d), "mc": e, "now": mc}));
            mal.insert(&m.file);
        }
    }
    let dep = |d: &Value, tipo: &str| -> Vec<String> { d["dp"].as_array().into_iter().flatten().filter(|x| x[1] == tipo).filter_map(|x| x[0].as_str()).map(String::from).collect() };
    for (m, d) in l {
        for p in dep(d, "incompatible") {
            let Some((o, od)) = por.get(&p).map(|k| &l[*k]) else { continue };
            if o.file == m.file || mal.contains(m.file.as_str()) || mal.contains(o.file.as_str()) {
                continue;
            }
            // se propone apagar el último que se añadió
            let (a, b) = if m.fecha >= o.fecha { ((m, d), (o, od)) } else { ((o, od), (m, d)) };
            out.push(json!({"t": "inc", "file": a.0.file, "name": nom(a.0, a.1), "other": nom(b.0, b.1)}));
            mal.insert(&a.0.file);
        }
    }
    // un jar que Modrinth no conoce puede ser justo la dependencia: si el nombre coincide, no se avisa
    let raros: Vec<String> = todos.iter().filter(|m| !l.iter().any(|x| x.0.file == m.file)).map(|m| llano(&m.file)).collect();
    let mut faltan: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (m, d) in l.iter().filter(|x| !mal.contains(x.0.file.as_str())) {
        for p in dep(d, "required") {
            let s = llano(pr[&p]["s"].as_str().unwrap_or(""));
            if por.contains_key(&p) || (!s.is_empty() && raros.iter().any(|r| r.contains(&s))) {
                continue;
            }
            let v = faltan.entry(p).or_default();
            let n = nom(m, d);
            if !v.contains(&n) {
                v.push(n);
            }
        }
    }
    json!({"problems": out, "missing": faltan.into_iter().map(|(p, by)| json!({"name": titulo(&p), "pid": p, "by": by})).collect::<Vec<_>>()})
}

impl Core {
    pub fn instalar_lista(&self, id: &str, l: &Value) -> Result<Value> {
        let i = self.instancia(id)?;
        let p: Vec<String> = textos(l).into_iter().take(100).map(String::from).collect();
        self.instalar_proyectos(&i, &p).map(|f| json!({"failed": f})).map_err(|e| if e.cancelado { e } else { Error::new(e.msg) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    use std::io::Write;

    fn jar(f: &str, fecha: u64) -> Jar {
        Jar { file: f.into(), activo: true, size: 1, sha1: f.into(), fecha }
    }
    #[test]
    fn revision() {
        let l = [jar("a.jar", 1), jar("forge.jar", 1), jar("viejo.jar", 1), jar("b.jar", 9), jar("cloth-config.jar", 1)];
        let k = vec![
            (&l[0], json!({"p": "A", "l": ["fabric"], "g": ["1.21.1"], "dp": [["FAPI", "required"], ["CC", "required"], ["B", "incompatible"]]})),
            (&l[1], json!({"p": "F", "l": ["forge"], "g": ["1.21.1"], "dp": [["NADA", "required"]]})),
            (&l[2], json!({"p": "V", "l": ["fabric"], "g": ["1.20", "1.20.1", "1.20.2-rc1"], "dp": []})),
            (&l[3], json!({"p": "B", "l": ["fabric"], "g": ["1.21.1"], "dp": []})),
        ];
        let pr = json!({"FAPI": {"n": "Fabric API", "s": "fabric-api"}, "CC": {"n": "Cloth", "s": "cloth-config"}, "A": {"n": "Mod A"}});
        let r = problemas(&l, &k, &pr, "fabric", "1.21.1");
        let t: Vec<_> = r["problems"].as_array().unwrap().iter().map(|x| (x["t"].as_str().unwrap(), x["file"].as_str().unwrap())).collect();
        assert_eq!(t, [("loader", "forge.jar"), ("mc", "viejo.jar"), ("inc", "b.jar")]);
        assert_eq!(r["problems"][1]["mc"], "1.20.1");
        assert_eq!(r["missing"], json!([{"name": "Fabric API", "pid": "FAPI", "by": ["Mod A"]}]));
    }
    #[test]
    fn gestor() {
        let (d, c) = core();
        let i = c.nueva_instancia(&json!({"mc": "1.21.1", "ld": "Fabric"})).unwrap();
        let id = i["id"].as_str().unwrap();
        let m = d.path().join("Mod.jar");
        std::fs::write(&m, "abc").unwrap();
        let f = m.to_str().unwrap();
        assert_eq!(c.mirar_soltados(&json!([f]))[0]["kind"], "mod");
        c.instalar_soltado(f, "mod", id).unwrap();
        assert_eq!(c.instalar_soltado(f, "mod", id).unwrap()["name"], "Mod (2).jar");
        assert_eq!(c.alternar_mod(id, "Mod.jar").unwrap(), "Mod.jar.disabled");
        let l = c.mods_json(id).unwrap();
        assert_eq!(l[1], json!({"file": "Mod.jar.disabled", "enabled": false, "size": 3, "sha1": "a9993e364706816aba3e25717850c26c9cd0d89d"}));
        assert_eq!(c.tiene_mods(id, &json!(["mod", "iris"])).unwrap(), json!({"mod": true, "iris": false}));
        assert!(c.quitar_mod(id, "../options.txt").is_err());
        c.quitar_mod(id, "Mod (2).jar").unwrap();
        assert_eq!(c.mods(id).unwrap().len(), 1);
        assert!(c.instalar_archivo(&json!({"inst": id, "url": "https://otro.com/a.jar", "name": "a.jar"})).is_err());
        assert!(c.instalar_archivo(&json!({"inst": id, "url": "https://cdn.modrinth.com/a.exe", "name": "a.exe"})).is_err());
    }
    #[test]
    fn tipos_de_zip() {
        let d = tempfile::tempdir().unwrap();
        for (n, k) in [("shaders/a.fsh", "shader"), ("x/pack.mcmeta", "resource"), ("mundo/level.dat", "world"), ("modrinth.index.json", "modpack"), ("nova-instance.json", "instance"), ("a.txt", "unknown")] {
            let p = d.path().join("z.zip");
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b"x").unwrap();
            z.finish().unwrap();
            assert_eq!(tipo_de(&p), k, "{n}");
        }
    }
}
