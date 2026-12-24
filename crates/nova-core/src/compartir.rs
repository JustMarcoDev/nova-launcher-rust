//! Compartir un modpack con un enlace. El enlace lleva solo datos (nombre, versión, cargador y huellas de archivos de Modrinth):
//! al instalar, las direcciones y los nombres salen de Modrinth, nunca del enlace.
use crate::datos::{self, Huella};
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::{bail, candado, perfiles, red, Core};
use base64::{prelude::BASE64_URL_SAFE_NO_PAD as B64, Engine};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

const WEB: &str = "https://justmarcodev.github.io/nova-launcher-web";
const API: &str = "https://api.modrinth.com/v2";
const MAX_TEXTO: usize = 200_000;
/// Tope ya descomprimido: frena las «bombas» de compresión.
const MAX_DATOS: u64 = 400_000;
const MAX_ARCHIVOS: usize = 800;
const TIPOS: [(&str, &str, &str); 3] = [("m", "mods", ".jar"), ("r", "resourcepacks", ".zip"), ("s", "shaderpacks", ".zip")];

#[derive(Debug, Clone, PartialEq)]
struct Archivo {
    tipo: usize,
    proyecto: String,
    version: String,
    sha1: String,
}
#[derive(Debug, Clone, PartialEq)]
struct Pack {
    nombre: String,
    mc: String,
    ld: String,
    lv: String,
    ram: u64,
    icono: String,
    color: String,
    archivos: Vec<Archivo>,
}

fn todos(s: &str, min: usize, max: usize, otros: &str) -> bool {
    (min..=max).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || otros.contains(c))
}
/// Se reconstruye entero a partir de campos conocidos y válidos.
fn validar(m: &Value) -> Result<Pack> {
    let t = |k: &str| m[k].as_str().unwrap_or("").to_string();
    if !m.is_object() {
        bail!("El modpack no tiene el formato correcto");
    }
    if m["v"] != 1 {
        bail!("Este enlace es de una versión de Nova Launcher más nueva: actualiza el launcher");
    }
    let n: String = t("n").chars().filter(|c| !c.is_control() && !"<>\"\\/:*?|".contains(*c)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
    let ld = Some(t("ld")).filter(|l| !l.is_empty()).unwrap_or("Vanilla".into());
    let (mc, lv, ic, co) = (t("mc"), t("lv"), t("ic"), t("co"));
    if n.is_empty() {
        bail!("Al modpack le falta el nombre");
    }
    if !todos(&mc, 1, 30, "._+-") || !mc.as_bytes()[0].is_ascii_alphanumeric() || !crate::version_ok(&mc) {
        bail!("Versión de Minecraft no válida");
    }
    if !["Vanilla", "Fabric", "Forge", "NeoForge"].contains(&ld.as_str()) {
        bail!("Cargador no válido");
    }
    if !lv.is_empty() && (!todos(&lv, 1, 40, "._+-") || !crate::version_ok(&lv)) {
        bail!("Versión del cargador no válida");
    }
    if ld != "Vanilla" && lv.is_empty() {
        bail!("Falta la versión del cargador");
    }
    let ram = if m["ram"].is_null() { 0 } else { m["ram"].as_u64().filter(|r| *r <= 64).ok_or_else(|| Error::new("RAM no válida"))? };
    if !todos(&ic, 0, 20, "_-") {
        bail!("Icono no válido");
    }
    if !(co.is_empty() || (co.len() == 7 && co.starts_with('#') && co[1..].bytes().all(|b| b.is_ascii_hexdigit()))) {
        bail!("Color no válido");
    }
    let f = m["f"].as_array().ok_or_else(|| Error::new("Faltan los archivos del modpack"))?;
    if f.len() > MAX_ARCHIVOS {
        bail!("El modpack tiene demasiados archivos (máximo {MAX_ARCHIVOS})");
    }
    let mut vistos = HashSet::new();
    let mut archivos = vec![];
    for e in f {
        let l: Vec<&str> = e.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let [a, p, v, h] = l[..] else { bail!("Un archivo del modpack no es válido") };
        let Some(tipo) = TIPOS.iter().position(|t| t.0 == a) else { bail!("Tipo de archivo no válido") };
        if !todos(p, 8, 8, "") || !todos(v, 8, 8, "") {
            bail!("Un identificador de Modrinth no es válido");
        }
        if h.len() != 40 || !h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            bail!("Una huella (sha1) no es válida");
        }
        if vistos.insert(h) {
            archivos.push(Archivo { tipo, proyecto: p.into(), version: v.into(), sha1: h.into() });
        }
    }
    Ok(Pack { nombre: n, mc, ld, lv, ram, icono: ic, color: co, archivos })
}
fn codificar(p: &Pack) -> Result<String> {
    let mut o = json!({"v": 1, "n": p.nombre, "mc": p.mc, "ld": p.ld, "f": p.archivos.iter().map(|a| json!([TIPOS[a.tipo].0, a.proyecto, a.version, a.sha1])).collect::<Vec<_>>()});
    for (k, v) in [("lv", &p.lv), ("ic", &p.icono), ("co", &p.color)] {
        if !v.is_empty() {
            o[k] = json!(v);
        }
    }
    if p.ram > 0 {
        o["ram"] = json!(p.ram);
    }
    let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
    z.write_all(o.to_string().as_bytes())?;
    let t = B64.encode(z.finish()?);
    if t.len() > MAX_TEXTO {
        bail!("El modpack es demasiado grande para un enlace");
    }
    Ok(t)
}
fn descodificar(t: &str) -> Result<Pack> {
    let t: String = t.split_whitespace().collect();
    if t.is_empty() {
        bail!("El enlace está vacío");
    }
    if t.len() > MAX_TEXTO {
        bail!("El enlace es demasiado grande");
    }
    let b = B64.decode(t.trim_end_matches('=')).map_err(|_| Error::new("El enlace no es válido"))?;
    let mut v = vec![];
    flate2::read::DeflateDecoder::new(&b[..]).take(MAX_DATOS + 1).read_to_end(&mut v).map_err(|_| Error::new("El enlace está dañado o incompleto"))?;
    if v.len() as u64 > MAX_DATOS {
        bail!("El enlace es demasiado grande");
    }
    validar(&serde_json::from_slice(&v).map_err(|_| Error::new("El enlace está dañado"))?)
}
/// Código suelto, `nova://pack?d=…` o `https://…/pack#…`.
fn de_enlace(t: &str) -> Result<Pack> {
    let t = t.trim();
    if t.is_empty() {
        bail!("Pega un enlace o un código");
    }
    if t.len() > MAX_TEXTO + 400 {
        bail!("El enlace es demasiado grande");
    }
    if !t.contains(':') {
        return descodificar(t);
    }
    let u = url::Url::parse(&t.split_whitespace().collect::<String>()).map_err(|_| Error::new("El enlace no es válido"))?;
    match u.scheme() {
        "nova" if u.host_str() == Some("pack") => descodificar(&u.query_pairs().find(|q| q.0 == "d").map(|q| q.1.into_owned()).unwrap_or_default()),
        "nova" => bail!("Este enlace de Nova no es de un modpack"),
        "https" if u.path().trim_end_matches('/').ends_with("/pack") => descodificar(u.fragment().unwrap_or("")),
        "https" => bail!("Este enlace no es de un modpack de Nova"),
        _ => bail!("Solo se aceptan enlaces nova:// o https://"),
    }
}
struct Bajada {
    tipo: usize,
    archivo: String,
    url: String,
    tam: u64,
    huella: Huella,
}
/// Cruza el enlace con lo que dice Modrinth. Devuelve lo que se descarga y los proyectos que faltan.
fn cruzar(p: &Pack, v: &[Value]) -> Result<(Vec<Bajada>, Vec<String>)> {
    let m: HashMap<&str, &Value> = v.iter().filter_map(|v| Some((v["id"].as_str()?, v))).collect();
    let (mut l, mut faltan) = (vec![], vec![]);
    for a in &p.archivos {
        let f = m.get(a.version.as_str()).filter(|v| v["project_id"] == a.proyecto).and_then(|v| v["files"].as_array()?.iter().find(|f| f["hashes"]["sha1"] == a.sha1));
        let datos = f.and_then(|f| Some((f["url"].as_str()?, f["filename"].as_str()?, f["size"].as_u64().unwrap_or(0), Huella::de_json(&f["hashes"])?)));
        let Some((u, n, tam, huella)) = datos else {
            faltan.push(a.proyecto.clone());
            continue;
        };
        if red::descarga_permitida(u).is_err() {
            bail!("El enlace apunta a una descarga que no es de Modrinth");
        }
        l.push(Bajada { tipo: a.tipo, archivo: n.into(), url: u.into(), tam, huella });
    }
    Ok((l, faltan))
}

impl Core {
    pub fn compartir_pack(&self, id: &str) -> Result<Value> {
        let i = self.instancia(id)?;
        let mut l: Vec<(usize, String, String)> = vec![];
        for (k, (_, sub, ext)) in TIPOS.iter().enumerate() {
            let d = self.dir_ins(id).join(sub);
            let mut n: Vec<String> = datos::nombres(&d).into_iter().filter(|f| f.to_lowercase().ends_with(ext) && d.join(f).is_file()).collect();
            n.sort_by_key(|f| f.to_lowercase());
            for f in n {
                l.push((k, datos::huella_archivo::<sha1::Sha1>(&d.join(&f))?, f));
            }
        }
        let hs: Vec<&String> = l.iter().map(|x| &x.1).collect::<HashSet<_>>().into_iter().collect();
        let v = if hs.is_empty() { Value::Null } else { self.red.post(&format!("{API}/version_files"), &json!({"hashes": hs, "algorithm": "sha1"})).map_err(|e| e.con("No se pudo consultar Modrinth"))? };
        let (mut f, mut fuera) = (vec![], vec![]);
        for (k, h, n) in &l {
            match (v[h]["project_id"].as_str(), v[h]["id"].as_str()) {
                (Some(p), Some(x)) => f.push(json!([TIPOS[*k].0, p, x, h])),
                _ => fuera.push(json!({"t": TIPOS[*k].0, "file": n})),
            }
        }
        let ld = i["ld"].as_str().unwrap_or("Vanilla");
        let mut lv = i["loaderVersion"].as_str().unwrap_or("").to_string();
        if ld != "Vanilla" && lv.is_empty() {
            let v = self.lista_cargador(ld, i["mc"].as_str().unwrap_or(""))?;
            lv = v.iter().find(|x| x["stable"] == true).or(v.first()).and_then(|x| x["v"].as_str().or(x["id"].as_str()).or(x["version"].as_str())).unwrap_or("").into();
        }
        let p = validar(&json!({"v": 1, "n": i["name"], "mc": i["mc"], "ld": ld, "lv": if ld == "Vanilla" { "" } else { &lv }, "ram": i["ram"].as_u64().unwrap_or(0), "ic": i["icon"], "co": i["color"], "f": f}))?;
        let d = codificar(&p)?;
        Ok(json!({"app": format!("nova://pack?d={d}"), "web": format!("{WEB}/pack#{d}"), "length": d.len(), "shared": p.archivos.len(), "left": fuera}))
    }
    fn con_ese_nombre(&self, n: &str) -> Option<Value> {
        let c = self.cfg();
        self.instancias().into_iter().find(|i| perfiles::visible(i, &self.perfil, &c) && i["name"].as_str().is_some_and(|x| x.trim().to_lowercase() == n.trim().to_lowercase()))
    }
    fn nombre_libre(&self, n: &str) -> String {
        if self.con_ese_nombre(n).is_none() {
            return n.into();
        }
        let corto: String = n.chars().take(35).collect();
        (2..).map(|k| format!("{corto} ({k})")).find(|x| self.con_ese_nombre(x).is_none()).unwrap_or_default()
    }
    fn resolver(&self, t: &str) -> Result<(Pack, Vec<Bajada>, Vec<String>)> {
        let p = de_enlace(t)?;
        let ids: Vec<&str> = p.archivos.iter().map(|a| a.version.as_str()).collect::<HashSet<_>>().into_iter().collect();
        let mut v = vec![];
        for x in ids.chunks(100) {
            v.extend(self.red.json(&format!("{API}/versions?ids={}", red::lista_url(x)))?.as_array().cloned().unwrap_or_default());
        }
        let (l, f) = cruzar(&p, &v)?;
        Ok((p, l, f))
    }
    pub fn mirar_pack(&self, a: &Value) -> Result<Value> {
        let mut o = match a["file"].as_str() {
            Some(f) => self.mirar_archivo(Path::new(f))?,
            None => {
                let (p, l, f) = self.resolver(a["text"].as_str().unwrap_or(""))?;
                let n = |t| l.iter().filter(|x| x.tipo == t).count();
                json!({"name": p.nombre, "mc": p.mc, "ld": p.ld, "lv": p.lv, "ram": p.ram, "mods": n(0), "resourcepacks": n(1), "shaders": n(2), "size": l.iter().map(|x| x.tam).sum::<u64>(), "missing": f.len()})
            }
        };
        o["exists"] = self.con_ese_nombre(o["name"].as_str().unwrap_or("")).map_or(Value::Null, |i| json!({"id": i["id"], "name": i["name"]}));
        Ok(o)
    }
    /// De un `.mrpack` o `.zip` de Nova se lee solo su índice.
    fn mirar_archivo(&self, f: &Path) -> Result<Value> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(f)?).map_err(|_| Error::new("Formato no reconocido: usa un .mrpack o un .zip exportado desde Nova Launcher"))?;
        let n: Vec<String> = z.file_names().map(String::from).collect();
        // algunos zips llevan todo dentro de una sola carpeta
        let mut leer = |que: &str| -> Option<(String, Value)> {
            let x = n.iter().find(|x| *x == que).or(n.iter().find(|x| x.matches('/').count() == 1 && x.ends_with(&format!("/{que}"))))?;
            let mut b = vec![];
            z.by_name(x).ok()?.take(20 << 20).read_to_end(&mut b).ok()?;
            Some((x[..x.len() - que.len()].into(), serde_json::from_slice(&b).ok()?))
        };
        let mods = |b: &str| n.iter().filter(|x| x.strip_prefix(b).is_some_and(|r| r.to_lowercase().ends_with(".jar") && !r.contains('/'))).count();
        if let Some((b, ix)) = leer("modrinth.index.json") {
            let d = &ix["dependencies"];
            let (ld, lv) = [("Fabric", "fabric-loader"), ("NeoForge", "neoforge"), ("Forge", "forge"), ("Quilt", "quilt-loader")].into_iter().find_map(|(l, k)| d[k].as_str().map(|v| (l, v))).unwrap_or(("Vanilla", ""));
            let l: Vec<&Value> = ix["files"].as_array().into_iter().flatten().filter(|f| f["env"]["client"] != "unsupported").collect();
            return Ok(json!({"name": ix["name"].as_str().unwrap_or("Modpack").chars().take(40).collect::<String>(), "mc": d["minecraft"], "ld": ld, "lv": lv, "ram": 0,
                "mods": l.iter().filter(|f| f["path"].as_str().is_some_and(|p| p.starts_with("mods/"))).count() + mods(&format!("{b}overrides/mods/")) + mods(&format!("{b}client-overrides/mods/")), "resourcepacks": 0, "shaders": 0,
                "size": l.iter().filter_map(|f| f["fileSize"].as_u64()).sum::<u64>(), "missing": 0, "unsupported": if ld == "Quilt" { "Los modpacks de Quilt no están soportados" } else { "" }}));
        }
        let (b, m) = leer("nova-instance.json").filter(|x| x.1["mc"].is_string()).ok_or_else(|| Error::new("Formato no reconocido: usa un .mrpack o un .zip exportado desde Nova Launcher"))?;
        Ok(json!({"name": m["name"].as_str().unwrap_or("Importada").chars().take(40).collect::<String>(), "mc": m["mc"], "ld": m["ld"].as_str().unwrap_or("Vanilla"), "lv": m["loaderVersion"].as_str().unwrap_or(""), "ram": m["ram"].as_u64().unwrap_or(0),
            "mods": mods(&format!("{b}mods/")), "resourcepacks": 0, "shaders": 0, "size": std::fs::metadata(f)?.len(), "missing": 0}))
    }
    /// Borra la instancia que se reemplaza, ya con la nueva instalada. Sus mundos quedan en las copias de seguridad de la nueva.
    fn reemplazar(&self, vieja: &str, nueva: &str) -> Result<()> {
        self.copiar_mundos(vieja, "antes de reemplazar el modpack", true)?;
        self.borrar_instancia(vieja)?;
        let d = self.root.join("backups");
        if d.join(vieja).is_dir() && !d.join(nueva).exists() {
            datos::mover(&d.join(vieja), &d.join(nueva))?;
        }
        Ok(())
    }
    pub fn instalar_compartido(&self, a: &Value) -> Result<Value> {
        let modo = a["mode"].as_str().unwrap_or("");
        let cerrada = |v: &Option<Value>| if modo == "replace" && v.as_ref().is_some_and(|i| self.abierta(i["id"].as_str().unwrap_or(""))) { Err(Error::new("Cierra Minecraft antes de reemplazar la instancia")) } else { Ok(()) };
        if let Some(f) = a["file"].as_str() {
            let vieja = self.con_ese_nombre(self.mirar_archivo(Path::new(f))?["name"].as_str().unwrap_or(""));
            cerrada(&vieja)?;
            let libre = vieja.as_ref().map(|v| self.nombre_libre(v["name"].as_str().unwrap_or("")));
            let mut r = self.importar_archivo(Path::new(f))?;
            let id = r["ins"]["id"].as_str().unwrap_or("").to_string();
            match (vieja, libre) {
                (Some(v), _) if modo == "replace" => self.reemplazar(v["id"].as_str().unwrap_or(""), &id)?,
                (Some(_), Some(n)) => r["ins"] = self.editar_instancia(&id, &json!({"name": n}))?,
                _ => {}
            }
            return Ok(r);
        }
        let paso = Mutex::new("leer el enlace");
        let r = (|| {
            let (p, l, faltan) = self.resolver(a["text"].as_str().unwrap_or(""))?;
            let vieja = self.con_ese_nombre(&p.nombre);
            if vieja.is_some() && modo != "replace" && modo != "copy" {
                bail!("Ya existe una instancia con ese nombre");
            }
            cerrada(&vieja)?;
            let nombre = if modo == "replace" { p.nombre.clone() } else { self.nombre_libre(&p.nombre) };
            let i = self.nueva_instancia(&json!({"name": nombre, "mc": p.mc, "ld": p.ld, "loaderVersion": p.lv, "ram": p.ram, "icon": p.icono, "color": p.color, "custom": true}))?;
            let id = i["id"].as_str().unwrap_or("").to_string();
            *candado(&paso) = "descargar los archivos";
            self.estado("Descargando modpack…");
            let (n, fallos) = (AtomicU64::new(0), Mutex::new(vec![]));
            let r = self.repartir(&l, 8, |x| x.tam, |x| {
                let (_, sub, ext) = TIPOS[x.tipo];
                let r = datos::nombre_archivo(&x.archivo).and_then(|f| {
                    if !f.to_lowercase().ends_with(ext) {
                        bail!("nombre de archivo no válido");
                    }
                    self.bajar(&x.url, &self.dir_ins(&id).join(sub).join(f), Opc { huella: Some(x.huella.clone()), en_grupo: true, avance: None })
                });
                match r {
                    Err(e) if e.cancelado => return Err(e),
                    Err(e) => candado(&fallos).push(format!("{} → {}", x.archivo, e.msg)),
                    Ok(_) => {}
                }
                self.progreso(n.fetch_add(1, Relaxed) + 1, l.len() as u64);
                Ok(())
            });
            if let Err(e) = r {
                let _ = self.borrar_instancia(&id);
                return Err(e);
            }
            let fallos = std::mem::take(&mut *candado(&fallos));
            if !fallos.is_empty() {
                self.informe("modpack-enlace", &Error::new(format!("{} archivos no se pudieron descargar", fallos.len())), "descargar los archivos", &[("Modpack", &p.nombre), ("Archivos que fallaron", &fallos.join("\n  "))]);
            }
            if let (Some(v), "replace") = (vieja, modo) {
                self.reemplazar(v["id"].as_str().unwrap_or(""), &id)?;
            }
            let k = fallos.len() + faltan.len();
            let t = if k > 0 { format!("{nombre} (faltan {k} archivos)") } else { nombre.clone() };
            self.estado(format!("Modpack instalado: {t}"));
            self.aviso_juego("download", &format!("Descarga terminada · {nombre}"));
            self.notificar("Modpack instalado", &t);
            Ok(json!({"ins": i, "failed": fallos.into_iter().chain(faltan).collect::<Vec<_>>()}))
        })();
        self.progreso(0, 0);
        r.map_err(|e| self.con_informe("modpack-enlace", e, &candado(&paso), &[("Qué se intentaba", "Instalar un modpack desde un enlace")]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    fn man() -> Value {
        json!({"v": 1, "n": " Mi <pack>\n ", "mc": "1.21.1", "ld": "Fabric", "lv": "0.16.9", "ram": 6, "co": "#ff00aa", "f": [["m", "AANobbMI", "abcd1234", "a".repeat(40)], ["s", "AANobbMJ", "abcd1235", "b".repeat(40)], ["m", "AANobbMI", "abcd1234", "a".repeat(40)]]})
    }
    #[test]
    fn ida_y_vuelta() {
        let p = validar(&man()).unwrap();
        assert_eq!((p.nombre.as_str(), p.archivos.len()), ("Mi pack", 2));
        let d = codificar(&p).unwrap();
        for l in [d.clone(), format!("nova://pack?d={d}"), format!("{WEB}/pack#{d}"), format!("{WEB}/pack/#{d}\n")] {
            assert_eq!(de_enlace(&l).unwrap(), p, "{l}");
        }
    }
    #[test]
    fn enlaces_malos() {
        for l in ["", "nova://otra?d=x", "https://x.com/otra#x", "http://x.com/pack#x", "file:///pack", "no válido", "AAAA", "nova://pack"] {
            assert!(de_enlace(l).is_err(), "{l}");
        }
        let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
        z.write_all(&vec![b' '; 5_000_000]).unwrap();
        assert!(descodificar(&B64.encode(z.finish().unwrap())).unwrap_err().msg.contains("grande"));
        for (k, v) in [("v", json!(2)), ("mc", json!("../x")), ("ld", json!("Otro")), ("lv", json!("")), ("ram", json!(99)), ("ic", json!("a/b")), ("co", json!("rojo")), ("f", json!([["x", "AANobbMI", "abcd1234", "a".repeat(40)]])), ("f", json!([["m", "../../..", "abcd1234", "a".repeat(40)]])), ("n", json!("<>"))] {
            let mut m = man();
            m[k] = v.clone();
            assert!(validar(&m).is_err(), "{k} {v}");
        }
    }
    #[test]
    fn solo_modrinth() {
        let p = validar(&man()).unwrap();
        let v = |u: &str| vec![json!({"id": "abcd1234", "project_id": "AANobbMI", "files": [{"url": u, "filename": "x.jar", "size": 5, "hashes": {"sha1": "a".repeat(40)}}]})];
        let (l, f) = cruzar(&p, &v("https://cdn.modrinth.com/x.jar")).unwrap();
        assert_eq!((l.len(), f), (1, vec!["AANobbMJ".to_string()]));
        assert!(cruzar(&p, &v("https://malo.net/x.jar")).is_err());
    }
    #[test]
    fn archivo_y_nombres() {
        let (d, c) = core();
        let i = c.nueva_instancia(&json!({"name": "Uno", "mc": "1.21.1"})).unwrap();
        let s = c.dir_ins(i["id"].as_str().unwrap()).join("saves/M");
        std::fs::create_dir_all(&s).unwrap();
        std::fs::write(s.join("level.dat"), include_bytes!("../recursos/banco/NovaBench/level.dat")).unwrap();
        let z = d.path().join("i.zip");
        c.exportar_zip(&i, &z, false).unwrap();
        let v = c.mirar_pack(&json!({"file": z})).unwrap();
        assert_eq!((&v["mc"], &v["exists"]["name"]), (&json!("1.21.1"), &json!("Uno")));
        let r = c.instalar_compartido(&json!({"file": z, "mode": "copy"})).unwrap();
        assert_eq!(r["ins"]["name"], "Uno (2)");
        c.borrar_instancia(r["ins"]["id"].as_str().unwrap()).unwrap();
        let r = c.instalar_compartido(&json!({"file": z, "mode": "replace"})).unwrap();
        assert_eq!(c.instancias().len(), 1);
        assert_eq!(c.copias(r["ins"]["id"].as_str().unwrap()).len(), 1, "los mundos de la anterior se conservan en una copia");
    }
}
