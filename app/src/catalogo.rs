//! Catálogo de Modrinth: buscar, elegir versión e instalar con sus dependencias. Todo se ejecuta fuera del hilo de la ventana.
use nova_core::error::{Error, Result};
use nova_core::{ipc, Core};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;

pub const CLASES: [(&str, &str, &str); 4] = [("mod", "Mods", "mods"), ("modpack", "Modpacks", ""), ("shader", "Shaders", "shaderpacks"), ("resourcepack", "Texturas", "resourcepacks")];
pub const ORDENES: [(&str, &str); 5] = [("relevance", "Relevancia"), ("downloads", "Más descargados"), ("follows", "Más seguidos"), ("newest", "Más nuevos"), ("updated", "Actualizados")];
type Lista = &'static [(&'static str, &'static str)];
pub fn categorias(k: &str) -> Lista {
    match k {
        "mod" => &[("optimization", "Optimización"), ("technology", "Tecnología"), ("magic", "Magia"), ("adventure", "Aventura"), ("utility", "Utilidad"), ("decoration", "Decoración"), ("storage", "Almacenamiento"), ("mobs", "Mobs"), ("equipment", "Equipo"), ("worldgen", "Mundo"), ("library", "Librerías"), ("food", "Comida"), ("game-mechanics", "Mecánicas"), ("transportation", "Transporte"), ("social", "Social"), ("management", "Gestión"), ("economy", "Economía"), ("minigame", "Minijuegos"), ("cursed", "Locuras")],
        "modpack" => &[("adventure", "Aventura"), ("technology", "Tecnología"), ("magic", "Magia"), ("optimization", "Optimización"), ("lightweight", "Ligeros"), ("quests", "Misiones"), ("multiplayer", "Multijugador"), ("challenging", "Difíciles"), ("kitchen-sink", "De todo"), ("combat", "Combate"), ("exploration", "Exploración")],
        "shader" => &[("realistic", "Realistas"), ("fantasy", "Fantasía"), ("cartoon", "Cartoon"), ("vanilla-like", "Estilo vanilla"), ("semi-realistic", "Semi-realistas"), ("potato", "Poco consumo"), ("high", "Alto rendimiento")],
        _ => &[("16x", "16x"), ("32x", "32x"), ("64x", "64x"), ("128x", "128x o más"), ("realistic", "Realistas"), ("fantasy", "Fantasía"), ("cartoon", "Cartoon"), ("vanilla-like", "Estilo vanilla"), ("themed", "Temáticos"), ("utility", "Utilidad")],
    }
}
pub fn carpeta(k: &str) -> &'static str {
    CLASES.iter().find(|x| x.0 == k).map_or("mods", |x| x.2)
}

#[derive(Clone, Default)]
pub struct Hit {
    /// El de Modrinth, o `cf:` y el de CurseForge.
    pub id: String,
    /// Página de CurseForge: sus modpacks se bajan desde allí.
    pub web: String,
    pub slug: String,
    pub t: String,
    pub d: String,
    pub i: String,
    pub a: String,
    pub dl: u64,
    pub fl: u64,
    pub mc: String,
    pub ld: String,
    pub c: Vec<&'static str>,
}
pub struct Busca {
    /// En CurseForge en vez de en Modrinth.
    pub cf: bool,
    pub clase: String,
    pub q: String,
    pub cat: String,
    pub orden: String,
    pub desde: usize,
    /// Solo lo que sirve para esta versión y cargador.
    pub para: Option<(String, String)>,
    pub fresco: bool,
}
fn cod(s: &str) -> String {
    nova_core::red::cod(s)
}
pub fn es_version(v: &str) -> bool {
    let p: Vec<&str> = v.split('.').collect();
    (2..=3).contains(&p.len()) && p.iter().all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()))
}
pub fn clave(v: &str) -> [u32; 3] {
    let mut p = v.split(['.', '-']).map(|x| x.parse().unwrap_or(0));
    [p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0)]
}

fn buscar_cf(c: &Arc<Core>, b: &Busca) -> Result<(Vec<Hit>, u64)> {
    let (mc, ld) = b.para.as_ref().map_or(("", ""), |p| (&p.0, &p.1));
    let r = ipc::atender(c, "cf:search", &json!({"kind": b.clase, "q": b.q, "sort": b.orden, "off": b.desde, "mc": mc, "ld": ld}))?;
    let l = r["hits"].as_array().into_iter().flatten().map(|h| {
        let s = |k: &str| h[k].as_str().unwrap_or("").to_string();
        Hit { id: format!("cf:{}", s("project_id")), web: s("link"), slug: s("slug"), t: s("title"), d: s("description"), i: s("icon_url"), a: s("author"), dl: h["downloads"].as_u64().unwrap_or(0), fl: h["follows"].as_u64().unwrap_or(0), mc: mc.into(), ..Default::default() }
    }).collect();
    Ok((l, r["total_hits"].as_u64().unwrap_or(0)))
}
pub fn buscar(c: &Arc<Core>, b: &Busca) -> Result<(Vec<Hit>, u64)> {
    if b.cf {
        return buscar_cf(c, b);
    }
    let mut f = vec![json!([format!("project_type:{}", b.clase)])];
    if let Some((mc, ld)) = &b.para {
        f.push(json!([format!("versions:{mc}")]));
        if b.clase == "mod" && ld != "Vanilla" {
            f.push(json!([format!("categories:{}", ld.to_lowercase())]));
        }
    }
    if !b.cat.is_empty() {
        f.push(json!([format!("categories:{}", b.cat)]));
    }
    let o = if b.orden == "relevance" && b.q.is_empty() { "downloads" } else { &b.orden };
    let u = format!("https://api.modrinth.com/v2/search?limit=30&offset={}&index={o}&query={}&facets={}", b.desde, cod(&b.q), cod(&json!(f).to_string()));
    let r = ipc::atender(c, "mods:search", &json!({"url": u, "fresh": b.fresco}))?;
    let cats = categorias(&b.clase);
    let l = r["hits"].as_array().into_iter().flatten().map(|h| {
        let s = |k: &str| h[k].as_str().unwrap_or("").to_string();
        let cs: Vec<&str> = h["display_categories"].as_array().or(h["categories"].as_array()).into_iter().flatten().filter_map(Value::as_str).collect();
        let vs: Vec<&str> = h["versions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        Hit {
            id: s("project_id"), web: String::new(), slug: s("slug"), t: s("title"), d: s("description"), i: s("icon_url"), a: s("author"),
            dl: h["downloads"].as_u64().unwrap_or(0), fl: h["follows"].as_u64().unwrap_or(0),
            mc: vs.iter().rfind(|v| es_version(v)).or(vs.last()).unwrap_or(&"").to_string(),
            ld: cs.iter().filter_map(|x| cargador(x)).collect::<Vec<_>>().join(" · "),
            c: cs.iter().filter_map(|x| cats.iter().find(|y| y.0 == *x)).map(|x| x.1).take(3).collect(),
        }
    }).collect();
    Ok((l, r["total_hits"].as_u64().unwrap_or(0)))
}
pub fn cargador(x: &str) -> Option<&'static str> {
    [("fabric", "Fabric"), ("forge", "Forge"), ("neoforge", "NeoForge"), ("quilt", "Quilt")].iter().find(|y| y.0 == x).map(|y| y.1)
}

#[derive(Clone)]
pub struct Version {
    pub nombre: String,
    pub num: String,
    pub mc: Vec<String>,
    pub ld: Vec<String>,
    pub tipo: String,
    pub fecha: String,
    pub archivo: Value,
    pub deps: Vec<String>,
}
fn version(v: &Value) -> Option<Version> {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let l = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
    let fs = v["files"].as_array()?;
    let f = fs.iter().find(|f| f["primary"] == true).or(fs.first())?;
    Some(Version {
        nombre: if s("name").is_empty() { s("version_number") } else { s("name") }, num: s("version_number"), mc: l("game_versions"), ld: l("loaders"), tipo: s("version_type"), fecha: s("date_published"),
        archivo: json!({"url": f["url"], "name": f["filename"], "sha1": f["hashes"]["sha1"], "sha512": f["hashes"]["sha512"]}),
        deps: v["dependencies"].as_array().into_iter().flatten().filter(|d| d["dependency_type"] == "required").filter_map(|d| Some(d["project_id"].as_str()?.to_string())).collect(),
    })
}
/// Versiones publicadas de un proyecto, las más nuevas primero. `para` limita a una versión del juego y un cargador.
pub fn versiones(c: &Arc<Core>, id: &str, para: Option<(&str, &str)>) -> Result<Vec<Version>> {
    if let Some(n) = id.strip_prefix("cf:") {
        let r = ipc::atender(c, "cf:files", &json!({"id": n}))?;
        let mut l: Vec<Version> = r.as_array().into_iter().flatten().filter_map(version).collect();
        if let Some((mc, ld)) = para {
            l.retain(|v| v.mc.iter().any(|x| x == mc) && (ld.is_empty() || ld == "Vanilla" || v.ld.contains(&ld.to_lowercase())));
        }
        l.sort_by(|a, b| b.fecha.cmp(&a.fecha));
        return Ok(l);
    }
    let mut u = format!("https://api.modrinth.com/v2/project/{}/version", cod(id));
    if let Some((mc, ld)) = para {
        u += &format!("?game_versions={}", cod(&json!([mc]).to_string()));
        if !ld.is_empty() && ld != "Vanilla" {
            u += &format!("&loaders={}", cod(&json!([ld.to_lowercase()]).to_string()));
        }
    }
    let r = ipc::atender(c, "http", &json!({"url": u}))?;
    let mut l: Vec<Version> = r.as_array().into_iter().flatten().filter_map(version).collect();
    l.sort_by(|a, b| b.fecha.cmp(&a.fecha));
    Ok(l)
}
fn bajar(c: &Arc<Core>, v: &Version, inst: &str, dir: &str) -> Result<()> {
    let mut a = v.archivo.clone();
    a["inst"] = json!(inst);
    a["dir"] = json!(dir);
    ipc::atender(c, "mod:install", &a).map(drop)
}
/// Instala una versión y, si es un mod, lo que necesita para funcionar. Una dependencia que falle no estropea lo demás.
pub fn instalar(c: &Arc<Core>, h: &Hit, v: &Version, clase: &str, inst: &Value) -> Result<()> {
    let id = inst["id"].as_str().unwrap_or("");
    bajar(c, v, id, carpeta(clase))?;
    if clase == "mod" {
        let (mc, ld) = (inst["mc"].as_str().unwrap_or(""), inst["ld"].as_str().unwrap_or(""));
        let mut vistos = HashSet::from([h.id.as_str()]);
        for d in v.deps.iter().filter(|d| vistos.insert(d)) {
            if let Ok(Some(x)) = versiones(c, d, Some((mc, ld))).map(|l| l.into_iter().next()) {
                let _ = bajar(c, &x, id, "mods");
            }
        }
    }
    Ok(())
}
/// La última versión que sirve para esa instancia.
pub fn instalar_ultima(c: &Arc<Core>, h: &Hit, clase: &str, inst: &Value) -> Result<()> {
    let mc = inst["mc"].as_str().unwrap_or("");
    let ld = if clase == "mod" { inst["ld"].as_str().unwrap_or("") } else { "" };
    let l = versiones(c, &h.id, Some((mc, ld)))?;
    let v = l.first().ok_or_else(|| Error::new(format!("Sin versión para Minecraft {mc}")))?;
    instalar(c, h, v, clase, inst)
}
pub fn cantidad(n: u64) -> String {
    let c = |x: f64, d: usize| { let s = format!("{x:.d$}"); s.strip_suffix(".0").map(String::from).unwrap_or(s) };
    match n {
        1_000_000.. => format!("{} M", c(n as f64 / 1e6, 1)),
        10_000.. => format!("{} k", c(n as f64 / 1e3, 0)),
        1_000.. => format!("{} k", c(n as f64 / 1e3, 1)),
        _ => n.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lee_una_version() {
        let v = version(&json!({"name": "", "version_number": "2", "game_versions": ["1.21"], "loaders": ["fabric"], "files": [{"url": "a", "filename": "a.jar"}, {"url": "b", "filename": "b.jar", "primary": true, "hashes": {"sha1": "h"}}],
            "dependencies": [{"dependency_type": "required", "project_id": "x"}, {"dependency_type": "optional", "project_id": "y"}, {"dependency_type": "required", "project_id": null}]})).unwrap();
        assert_eq!((v.nombre.as_str(), &v.archivo["name"], &v.archivo["sha1"], v.deps), ("2", &json!("b.jar"), &json!("h"), vec!["x".to_string()]));
        assert!(version(&json!({"files": []})).is_none());
    }
    #[test]
    fn numeros() {
        assert_eq!([cantidad(999), cantidad(1500), cantidad(15_400), cantidad(2_000_000)], ["999", "1.5 k", "15 k", "2 M"]);
        assert!(es_version("1.21.1") && es_version("1.21") && !es_version("24w14a") && !es_version("1.21-pre1"));
        assert!(clave("1.21.1") > clave("1.9.4"));
    }
}
