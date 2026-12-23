//! Lee la ficha de una versión (la de Mojang y, si hay, la del cargador que hereda de ella) y descarga lo que falte.
use crate::bail;
use crate::datos::{self, segura, Huella};
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::red::MANIFIESTO;
use crate::{version_ok, Core};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const LIBRERIAS: &str = "https://libraries.minecraft.net/";
const RECURSOS: &str = "https://resources.download.minecraft.net";

/// Un archivo que tiene que estar en el disco.
#[derive(Debug, Clone)]
pub struct Pieza {
    pub url: String,
    pub dest: PathBuf,
    pub huella: Option<Huella>,
    pub tam: u64,
}
impl Pieza {
    /// Como las descargas solo toman su nombre al comprobarse, basta con que exista y mida lo que debe.
    pub fn esta(&self) -> bool {
        std::fs::metadata(&self.dest).is_ok_and(|m| m.is_file() && (self.tam == 0 || m.len() == self.tam))
    }
}

/// Todo lo necesario para arrancar una versión.
#[derive(Debug, Clone)]
pub struct Lista {
    pub id: String,
    pub ficha: Value,
    pub classpath: Vec<PathBuf>,
    pub nativos: PathBuf,
    pub indice: String,
    pub recursos: PathBuf,
    /// Versiones antiguas: los recursos van dentro de la carpeta del juego.
    pub recursos_en_juego: bool,
    pub registro: Option<String>,
}

/// Opciones que activan argumentos opcionales de la ficha.
#[derive(Debug, Default, Clone)]
pub struct Rasgos {
    pub resolucion: bool,
    pub mundo: bool,
    pub servidor: bool,
}

/// ¿Se aplica un elemento con estas reglas en Windows de 64 bits?
pub fn reglas(r: &Value, f: &Rasgos) -> bool {
    let Some(a) = r.as_array() else { return true };
    let mut ok = false;
    for x in a {
        let os = &x["os"];
        let mut v = os["name"].as_str().is_none_or(|n| n == "windows") && os["arch"].as_str().is_none_or(|a| a == "x86_64" || a == "amd64");
        if let Some(re) = os["version"].as_str() {
            v &= regex::Regex::new(re).is_ok_and(|re| re.is_match("10.0"));
        }
        for (k, w) in x["features"].as_object().into_iter().flatten() {
            let tengo = match k.as_str() {
                "has_custom_resolution" => f.resolucion,
                "is_quick_play_singleplayer" => f.mundo,
                "is_quick_play_multiplayer" => f.servidor,
                "has_quick_plays_support" => f.mundo || f.servidor,
                _ => false,
            };
            v &= tengo == w.as_bool().unwrap_or(true);
        }
        if v {
            ok = x["action"] == "allow";
        }
    }
    ok
}

/// `grupo:nombre:versión[:clasificador][@ext]` → (ruta del repositorio, clave sin versión).
pub fn maven(n: &str) -> Result<(String, String)> {
    let (c, ext) = n.split_once('@').unwrap_or((n, "jar"));
    let p: Vec<&str> = c.split(':').collect();
    if p.len() < 3 || p.iter().any(|x| x.is_empty()) {
        bail!("Librería no válida: {n}");
    }
    let cl = p.get(3).map(|x| format!("-{x}")).unwrap_or_default();
    Ok((format!("{}/{}/{v}/{}-{v}{cl}.{ext}", p[0].replace('.', "/"), p[1], p[1], v = p[2]), format!("{}:{}{cl}@{ext}", p[0], p[1])))
}

/// Une la ficha de un cargador con la de Minecraft de la que hereda.
pub fn unir(hija: Value, madre: Value) -> Value {
    let mut r = madre;
    let lib = |v: &Value| v["libraries"].as_array().cloned().unwrap_or_default();
    // las del cargador van delante: si hay dos versiones de la misma librería gana la suya
    r["libraries"] = json!([lib(&hija), lib(&r)].concat());
    for k in ["game", "jvm"] {
        let a = hija["arguments"][k].as_array().cloned().unwrap_or_default();
        if !a.is_empty() {
            let mut b = r["arguments"][k].as_array().cloned().unwrap_or_default();
            b.extend(a);
            r["arguments"][k] = json!(b);
        }
    }
    for k in ["id", "mainClass", "minecraftArguments", "type"] {
        if hija[k].is_string() {
            r[k] = hija[k].clone();
        }
    }
    if hija["logging"]["client"].is_object() {
        r["logging"] = hija["logging"].clone();
    }
    r
}

fn direccion(u: &str) -> Result<String> {
    let u = u.replace("http://files.minecraftforge.net/maven/", "https://maven.minecraftforge.net/");
    let u = if let Some(x) = u.strip_prefix("http://") { format!("https://{x}") } else { u };
    if !u.starts_with("https://") {
        bail!("Dirección de descarga no segura: {u}");
    }
    Ok(u)
}

/// Lo que sale de `libraries`: archivos para el classpath, nativos antiguos que hay que extraer y descargas.
pub struct Librerias {
    pub classpath: Vec<PathBuf>,
    pub nativos: Vec<PathBuf>,
    pub piezas: Vec<Pieza>,
    /// Las genera el instalador del cargador: no se pueden descargar.
    pub locales: Vec<PathBuf>,
}
pub fn librerias(ficha: &Value, dir: &Path) -> Result<Librerias> {
    let mut o = Librerias { classpath: vec![], nativos: vec![], piezas: vec![], locales: vec![] };
    let mut vistas = HashSet::new();
    let pieza = |a: &Value, ruta: &str| -> Result<Pieza> {
        Ok(Pieza { url: a["url"].as_str().unwrap_or("").into(), dest: segura(dir, ruta)?, huella: Huella::de_json(a), tam: a["size"].as_u64().unwrap_or(0) })
    };
    for l in ficha["libraries"].as_array().into_iter().flatten() {
        if !reglas(&l["rules"], &Rasgos::default()) || l["clientreq"] == false {
            continue;
        }
        let nombre = l["name"].as_str().unwrap_or("");
        let (ruta, clave) = maven(nombre)?;
        let d = &l["downloads"];
        if let Some(c) = l["natives"]["windows"].as_str() {
            let c = c.replace("${arch}", "64");
            if vistas.insert(format!("nativo {clave}")) {
                let a = &d["classifiers"][&c];
                let (r2, _) = maven(&format!("{nombre}:{c}"))?;
                let mut p = pieza(a, a["path"].as_str().unwrap_or(&r2))?;
                if p.url.is_empty() {
                    if d.is_object() {
                        continue; // esta librería no tiene nativos para 64 bits
                    }
                    p.url = format!("{}{r2}", direccion(l["url"].as_str().unwrap_or(LIBRERIAS))?);
                }
                o.nativos.push(p.dest.clone());
                o.piezas.push(p);
            }
            if !d["artifact"].is_object() {
                continue;
            }
        }
        let a = &d["artifact"];
        if d.is_object() && !a.is_object() {
            continue;
        }
        if !vistas.insert(clave) {
            continue;
        }
        let mut p = pieza(a, a["path"].as_str().unwrap_or(&ruta))?;
        if a.is_object() {
            if p.url.is_empty() {
                o.locales.push(p.dest.clone());
                o.classpath.push(p.dest);
                continue;
            }
            p.url = direccion(&p.url)?;
        } else {
            let base = direccion(l["url"].as_str().filter(|u| !u.is_empty()).unwrap_or(LIBRERIAS))?;
            p.url = format!("{}/{ruta}", base.trim_end_matches('/'));
            p.huella = Huella::de_json(l);
            p.tam = l["size"].as_u64().unwrap_or(0);
        }
        o.classpath.push(p.dest.clone());
        o.piezas.push(p);
    }
    Ok(o)
}

impl Core {
    pub fn dir_versiones(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn ficha_de(&self, id: &str) -> PathBuf {
        self.dir_versiones().join(id).join(format!("{id}.json"))
    }
    /// Lista oficial de versiones; sin conexión, la última guardada.
    pub fn lista_versiones(&self) -> Result<Value> {
        let m = self.red.json(MANIFIESTO).map_err(|e| e.con("No se pudo cargar la lista de versiones"))?;
        Ok(json!(m["versions"].as_array().into_iter().flatten().map(|v| json!({"id": v["id"], "type": v["type"]})).collect::<Vec<_>>()))
    }
    /// Ficha de Minecraft sin cargador.
    pub fn ficha(&self, mc: &str) -> Result<Value> {
        if !version_ok(mc) {
            bail!("Versión no válida: {mc}");
        }
        let f = self.ficha_de(mc);
        if let Some(v) = datos::leer_json(&f).filter(|v| v["mainClass"].is_string() && v["inheritsFrom"].is_null()) {
            return Ok(v);
        }
        let m = self.red.json(MANIFIESTO)?;
        let e = m["versions"].as_array().into_iter().flatten().find(|v| v["id"] == mc).ok_or_else(|| Error::new(format!("Minecraft {mc} no existe")))?;
        let u = e["url"].as_str().unwrap_or("");
        let v: Value = serde_json::from_slice(&self.red.bytes(&direccion(u)?, Huella::de(e["sha1"].as_str(), None).as_ref())?)?;
        datos::guardar_json(&f, &v)?;
        Ok(v)
    }
    pub fn java_de(ficha: &Value) -> u32 {
        ficha["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32
    }

    /// Descarga lo que falte, varios a la vez.
    pub fn completar(&self, piezas: Vec<Pieza>, hilos: usize, avance: &(dyn Fn(u64, u64) + Sync)) -> Result<()> {
        let mut vistos = HashSet::new();
        let falta: Vec<Pieza> = piezas.into_iter().filter(|p| vistos.insert(p.dest.clone()) && !p.esta()).collect();
        if falta.is_empty() {
            return Ok(());
        }
        let peso = |p: &Pieza| p.tam.max(1024);
        let total: u64 = falta.iter().map(peso).sum();
        let hecho = AtomicU64::new(0);
        avance(0, total);
        self.repartir(&falta, hilos, peso, |p| {
            self.bajar(&p.url, &p.dest, Opc { huella: p.huella.clone(), en_grupo: true, avance: None }).map_err(|e| {
                let n = p.dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if e.cancelado { e } else { e.con(&n) }
            })?;
            avance(hecho.fetch_add(peso(p), Relaxed) + peso(p), total);
            Ok(())
        })
    }

    /// Deja lista una versión: `id` es la carpeta de `versions` (la de Minecraft o la del cargador).
    pub fn preparar_version(&self, mc: &str, id: &str, avance: &(dyn Fn(u64, u64) + Sync)) -> Result<Lista> {
        let madre = self.ficha(mc)?;
        let ficha = if id == mc {
            madre
        } else {
            let h = datos::leer_json(&self.ficha_de(id)).ok_or_else(|| Error::new(format!("Falta la ficha de {id}")))?;
            unir(h, madre)
        };
        let lib = librerias(&ficha, &self.root.join("libraries"))?;
        if let Some(f) = lib.locales.iter().find(|f| !f.is_file()) {
            bail!("Falta {} del cargador", f.file_name().unwrap_or_default().to_string_lossy());
        }
        let mut piezas = lib.piezas;
        let c = &ficha["downloads"]["client"];
        let jar = self.dir_versiones().join(mc).join(format!("{mc}.jar"));
        piezas.push(Pieza { url: direccion(c["url"].as_str().unwrap_or(""))?, dest: jar.clone(), huella: Huella::de_json(c), tam: c["size"].as_u64().unwrap_or(0) });
        let assets = self.root.join("assets");
        let reg = &ficha["logging"]["client"];
        let mut registro = None;
        if let (Some(a), Some(n)) = (reg["argument"].as_str(), reg["file"]["id"].as_str()) {
            let f = segura(&assets.join("log_configs"), n)?;
            registro = Some(a.replace("${path}", &f.to_string_lossy()));
            piezas.push(Pieza { url: direccion(reg["file"]["url"].as_str().unwrap_or(""))?, dest: f, huella: Huella::de_json(&reg["file"]), tam: reg["file"]["size"].as_u64().unwrap_or(0) });
        }

        // índice de sonidos, idiomas y demás recursos
        let ai = &ficha["assetIndex"];
        let indice = ai["id"].as_str().or(ficha["assets"].as_str()).unwrap_or("legacy").to_string();
        let fi = segura(&assets.join("indexes"), &format!("{indice}.json"))?;
        let pi = Pieza { url: direccion(ai["url"].as_str().unwrap_or(""))?, dest: fi.clone(), huella: Huella::de_json(ai), tam: ai["size"].as_u64().unwrap_or(0) };
        if !pi.esta() {
            self.bajar(&pi.url, &pi.dest, Opc::con(pi.huella))?;
        }
        let ix = datos::leer_json(&fi).ok_or_else(|| Error::new("El índice de recursos no se puede leer"))?;
        let mut recursos: Vec<(String, PathBuf)> = vec![];
        for (n, o) in ix["objects"].as_object().into_iter().flatten() {
            let h = o["hash"].as_str().filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(|| Error::new("Índice de recursos no válido"))?;
            let dest = assets.join("objects").join(&h[..2]).join(h);
            piezas.push(Pieza { url: format!("{RECURSOS}/{}/{h}", &h[..2]), dest: dest.clone(), huella: Some(Huella::Sha1(h.into())), tam: o["size"].as_u64().unwrap_or(0) });
            recursos.push((n.clone(), dest));
        }
        self.completar(piezas, 24, avance)?;

        let en_juego = ix["map_to_resources"] == true;
        let mut dir_rec = assets.clone();
        if en_juego || ix["virtual"] == true {
            dir_rec = assets.join("virtual").join(&indice);
            for (n, f) in &recursos {
                copiar_si_falta(f, &segura(&dir_rec, n)?)?;
            }
        }
        let nativos = self.dir_versiones().join(id).join("natives");
        std::fs::create_dir_all(&nativos)?;
        for n in &lib.nativos {
            // solo las DLL sueltas; si ya están (otra instancia abierta las tiene bloqueadas) no se tocan
            datos::descomprimir_si(n, &nativos, &|x| x.to_lowercase().ends_with(".dll") && !x.contains(['/', '\\']) && !nativos.join(x).exists())?;
        }
        // Igual que el launcher oficial, el jar del cliente va con el nombre de la versión del cargador (Forge y NeoForge lo buscan así)
        let mio = self.dir_versiones().join(id).join(format!("{id}.jar"));
        copiar_si_falta(&jar, &mio)?;
        let mut classpath = lib.classpath;
        classpath.push(mio);
        Ok(Lista { id: id.into(), ficha, classpath, nativos, indice, recursos: dir_rec, recursos_en_juego: en_juego, registro })
    }
}

fn copiar_si_falta(a: &Path, b: &Path) -> Result<()> {
    let tam = std::fs::metadata(a)?.len();
    if a == b || std::fs::metadata(b).is_ok_and(|m| m.len() == tam) {
        return Ok(());
    }
    if let Some(d) = b.parent() {
        std::fs::create_dir_all(d)?;
    }
    datos::borrar(b)?;
    if std::fs::hard_link(a, b).is_err() {
        std::fs::copy(a, b)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglas_de_mojang() {
        let r = |v: Value| reglas(&v, &Rasgos::default());
        assert!(r(Value::Null));
        assert!(r(json!([{"action": "allow"}, {"action": "disallow", "os": {"name": "osx"}}])));
        assert!(!r(json!([{"action": "allow", "os": {"name": "linux"}}])));
        assert!(!r(json!([{"action": "allow"}, {"action": "disallow", "os": {"name": "windows"}}])));
        assert!(!r(json!([{"action": "allow", "os": {"arch": "x86"}}])));
        assert!(r(json!([{"action": "allow", "os": {"name": "windows", "version": "^10\\."}}])));
        let res = json!([{"action": "allow", "features": {"has_custom_resolution": true}}]);
        assert!(!r(res.clone()));
        assert!(reglas(&res, &Rasgos { resolucion: true, ..Default::default() }));
        assert!(!r(json!([{"action": "allow", "features": {"is_demo_user": true}}])));
    }
    #[test]
    fn rutas_maven() {
        assert_eq!(maven("net.fabricmc:fabric-loader:0.16.0").unwrap().0, "net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar");
        assert_eq!(maven("a.b:c:1:win@zip").unwrap(), ("a/b/c/1/c-1-win.zip".into(), "a.b:c-win@zip".into()));
        assert!(maven("a:b").is_err());
    }
    #[test]
    fn cargador_sobre_minecraft() {
        let madre = json!({"id": "1.21", "mainClass": "net.minecraft.Main", "arguments": {"game": ["--a"], "jvm": ["-x"]}, "logging": {"client": {"argument": "z"}},
            "libraries": [{"name": "org.ow2.asm:asm:9.3", "downloads": {"artifact": {"path": "p/asm-9.3.jar", "url": "https://l/asm", "sha1": "a".repeat(40), "size": 3}}},
                          {"name": "x:mac:1", "rules": [{"action": "allow", "os": {"name": "osx"}}]}]});
        let hija = json!({"id": "fabric-x", "inheritsFrom": "1.21", "mainClass": "Knot", "arguments": {"game": [], "jvm": ["-DFabric"]}, "logging": {},
            "libraries": [{"name": "org.ow2.asm:asm:9.7", "url": "https://maven.fabricmc.net/", "sha1": "b".repeat(40), "size": 9}, {"name": "f:gen:1", "downloads": {"artifact": {"path": "f/gen.jar", "url": ""}}}]});
        let u = unir(hija, madre);
        assert_eq!(u["mainClass"], "Knot");
        assert_eq!(u["arguments"]["jvm"], json!(["-x", "-DFabric"]));
        assert_eq!(u["logging"]["client"]["argument"], "z");
        let l = librerias(&u, Path::new("L")).unwrap();
        assert_eq!(l.classpath.len(), 2, "una sola versión de cada librería y nada de macOS");
        assert_eq!(l.piezas.len(), 1);
        assert_eq!(l.piezas[0].url, "https://maven.fabricmc.net/org/ow2/asm/asm/9.7/asm-9.7.jar");
        assert_eq!(l.locales.len(), 1);
    }
    #[test]
    fn nativos_antiguos_y_rutas_malas() {
        let f = json!({"libraries": [{"name": "o:lwjgl-platform:2.9.4", "natives": {"windows": "natives-windows"},
            "downloads": {"classifiers": {"natives-windows": {"path": "o/n.jar", "url": "https://l/n.jar"}}}}]});
        let l = librerias(&f, Path::new("L")).unwrap();
        assert_eq!((l.nativos.len(), l.classpath.len(), l.piezas.len()), (1, 0, 1));
        let mala = json!({"libraries": [{"name": "a:b:1", "downloads": {"artifact": {"path": "../../x.jar", "url": "https://l/x"}}}]});
        assert!(librerias(&mala, Path::new("L")).is_err());
        assert!(direccion("ftp://x").is_err());
        assert_eq!(direccion("http://files.minecraftforge.net/maven/a").unwrap(), "https://maven.minecraftforge.net/a");
    }
}
