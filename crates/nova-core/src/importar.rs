//! Traer instancias de otros launchers (incluido el Nova Launcher de Electron). Los originales solo se leen: se copia, nunca se mueve.
use crate::bail;
use crate::datos;
use crate::error::{Error, Result};
use crate::red::MANIFIESTO;
use crate::{version_ok, Core};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const COSAS: [&str; 13] = ["saves", "mods", "config", "resourcepacks", "shaderpacks", "screenshots", "options.txt", "optionsof.txt", "servers.dat", "defaultconfigs", "kubejs", "scripts", "schematics"];

/// Lee un JSON ajeno sin tocar nada (el lector normal repara el archivo si está mal; aquí no se puede).
fn leer(f: &Path) -> Value {
    std::fs::read(f).ok().and_then(|b| serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).ok()).unwrap_or(Value::Null)
}
fn cuantos(d: PathBuf) -> usize {
    datos::nombres(&d).len()
}
/// «21.1.77» → 1.21.1; «26.1.0.5» → 26.1.
fn mc_de_neo(v: &str) -> String {
    let p: Vec<&str> = v.split('.').collect();
    let n = |i: usize| p.get(i).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    let cola = |x: u32| if x > 0 { format!(".{x}") } else { String::new() };
    if n(0) >= 26 { format!("{}.{}{}", n(0), n(1), cola(if p.len() > 3 { n(2) } else { 0 })) } else { format!("1.{}{}", n(0), cola(n(1))) }
}
/// Nombre de versión instalada → (Minecraft, cargador, versión del cargador).
fn leer_id(id: &str) -> (String, &'static str, String) {
    if let Some((v, mc)) = id.strip_prefix("fabric-loader-").and_then(|r| r.split_once('-')) {
        return (mc.into(), "Fabric", v.into());
    }
    if let Some(v) = id.strip_prefix("neoforge-") {
        return (mc_de_neo(v), "NeoForge", v.into());
    }
    if let Some((mc, v)) = id.split_once("-forge") {
        return (mc.into(), "Forge", v.trim_start_matches('-').into());
    }
    (id.into(), "Vanilla", String::new())
}

struct Hallada<'a> {
    src: &'a str,
    label: &'a str,
    name: String,
    dir: PathBuf,
    mc: String,
    ld: &'a str,
    lv: String,
    mal: &'a str,
}
impl Hallada<'_> {
    fn json(self) -> Value {
        json!({"src": self.src, "label": self.label, "name": self.name, "dir": self.dir.to_string_lossy(), "mc": self.mc, "ld": self.ld, "loaderVersion": self.lv,
            "worlds": cuantos(self.dir.join("saves")), "mods": cuantos(self.dir.join("mods")), "unsupported": self.mal})
    }
}
const QUILT: &str = "Quilt no está soportado";

pub fn buscar(ap: &Path, casa: &Path) -> Vec<Value> {
    let mut out = vec![];
    let t = |v: &Value| v.as_str().unwrap_or("").to_string();

    // Nova Launcher (Electron)
    let nova = ap.join(".nova");
    for i in leer(&nova.join("instances.json")).as_array().into_iter().flatten() {
        let id = t(&i["id"]);
        let Ok(dir) = datos::segura(&nova.join("instances"), &id) else { continue };
        if i["hidden"] == true || !dir.is_dir() {
            continue;
        }
        let ld = ["Fabric", "Forge", "NeoForge"].into_iter().find(|x| i["ld"] == *x).unwrap_or("Vanilla");
        out.push(Hallada { src: "nova", label: "Nova Launcher", name: t(&i["name"]), dir, mc: t(&i["mc"]), ld, lv: t(&i["loaderVersion"]), mal: "" }.json());
    }

    let of = ap.join(".minecraft");
    if of.join("saves").is_dir() || of.join("launcher_profiles.json").is_file() {
        let p = leer(&of.join("launcher_profiles.json"));
        let id = p["profiles"].as_object().into_iter().flatten().map(|x| x.1).filter(|x| x["lastVersionId"].as_str().is_some_and(|v| !v.starts_with("latest-"))).max_by_key(|x| t(&x["lastUsed"])).map(|x| t(&x["lastVersionId"])).unwrap_or_default();
        let (mc, ld, lv) = leer_id(&id);
        out.push(Hallada { src: "official", label: "Launcher oficial", name: "Minecraft oficial".into(), dir: of, mc, ld, lv, mal: "" }.json());
    }

    for base in [casa.join("curseforge/minecraft/Instances"), casa.join("Documents/curseforge/minecraft/Instances")] {
        for d in datos::carpetas(&base) {
            let j = leer(&base.join(&d).join("minecraftinstance.json"));
            if !j.is_object() {
                continue;
            }
            let bn = t(&j["baseModLoader"]["name"]).to_lowercase();
            let (tipo, resto) = bn.split_once('-').unwrap_or((&bn, ""));
            let ld = match tipo { "fabric" => "Fabric", "neoforge" => "NeoForge", "forge" => "Forge", _ => "Vanilla" };
            let lv = if ld == "Vanilla" { "" } else { resto.split('-').next().unwrap_or("") };
            let mc = [t(&j["gameVersion"]), t(&j["baseModLoader"]["minecraftVersion"])].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
            out.push(Hallada { src: "curseforge", label: "CurseForge", name: j["name"].as_str().unwrap_or(&d).into(), dir: base.join(&d), mc, ld, lv: lv.into(), mal: if tipo == "quilt" { QUILT } else { "" } }.json());
        }
    }

    for (src, label, base) in [("prism", "Prism", ap.join("PrismLauncher/instances")), ("multimc", "MultiMC", ap.join("MultiMC/instances"))] {
        for d in datos::carpetas(&base) {
            let b = base.join(&d);
            let pk = leer(&b.join("mmc-pack.json"));
            if !pk["components"].is_array() {
                continue;
            }
            let v = |u: &str| pk["components"].as_array().into_iter().flatten().find(|c| c["uid"] == u).map(|c| t(&c["version"])).unwrap_or_default();
            let cfg = std::fs::read_to_string(b.join("instance.cfg")).unwrap_or_default();
            let name = cfg.lines().find_map(|l| l.strip_prefix("name=")).map(|x| x.trim().to_string()).unwrap_or(d);
            let (ld, lv) = [("Fabric", "net.fabricmc.fabric-loader"), ("NeoForge", "net.neoforged"), ("Forge", "net.minecraftforge")].into_iter().map(|(l, u)| (l, v(u))).find(|x| !x.1.is_empty()).unwrap_or(("Vanilla", String::new()));
            let dir = [b.join(".minecraft"), b.join("minecraft")].into_iter().find(|p| p.is_dir()).unwrap_or(b);
            out.push(Hallada { src, label, name, dir, mc: v("net.minecraft"), ld, lv, mal: if v("org.quiltmc.quilt-loader").is_empty() { "" } else { QUILT } }.json());
        }
    }
    out
}
pub fn buscar_aqui() -> Vec<Value> {
    let e = |k| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    buscar(&e("APPDATA"), &e("USERPROFILE"))
}

impl Core {
    /// Copia una de las instancias que devolvió `buscar`.
    pub fn importar(&self, lista: &[Value], dir: &str) -> Result<Value> {
        let x = lista.iter().find(|x| x["dir"] == dir).ok_or_else(|| Error::new("No se encontró esa instancia"))?;
        if let Some(m) = x["unsupported"].as_str().filter(|m| !m.is_empty()) {
            bail!("{m}");
        }
        let mc = match x["mc"].as_str().filter(|m| !m.is_empty()) {
            Some(m) => m.to_string(),
            None => self.red.json(MANIFIESTO)?["latest"]["release"].as_str().unwrap_or("").to_string(),
        };
        let estable = mc.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        let lv = x["loaderVersion"].as_str().filter(|v| version_ok(v)).unwrap_or("");
        let i = self.nueva_instancia(&json!({"name": x["name"], "mc": mc, "ld": x["ld"], "loaderVersion": lv, "type": if estable { "release" } else { "snapshot" }, "custom": true}))?;
        let id = i["id"].as_str().unwrap_or("").to_string();
        let r = (|| -> Result<()> {
            for c in COSAS {
                let (a, b) = (Path::new(dir).join(c), self.dir_ins(&id).join(c));
                if a.is_dir() {
                    self.estado(format!("Importando: {c}…"));
                    datos::copiar_carpeta(&a, &b, &|_| true)?;
                } else if a.is_file() {
                    std::fs::copy(a, b)?;
                }
            }
            Ok(())
        })();
        self.estado("");
        if let Err(e) = r {
            let _ = self.borrar_instancia(&id);
            return Err(e.con("No se pudo importar"));
        }
        self.notificar("Instancia importada", i["name"].as_str().unwrap_or(""));
        Ok(json!({"ins": i}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    #[test]
    fn nombres_de_version() {
        assert_eq!(leer_id("fabric-loader-0.16.0-1.21.1"), ("1.21.1".into(), "Fabric", "0.16.0".into()));
        assert_eq!(leer_id("1.20.1-forge-47.2.0"), ("1.20.1".into(), "Forge", "47.2.0".into()));
        assert_eq!(leer_id("neoforge-21.1.77"), ("1.21.1".into(), "NeoForge", "21.1.77".into()));
        assert_eq!(mc_de_neo("21.0.5"), "1.21");
        assert_eq!(mc_de_neo("26.1.0.5"), "26.1");
    }
    #[test]
    fn copia_sin_tocar_el_original() {
        let (d, c) = core();
        let ap = d.path().join("ap");
        let o = ap.join(".nova/instances/abc");
        std::fs::create_dir_all(o.join("saves/mundo")).unwrap();
        std::fs::write(o.join("saves/mundo/level.dat"), "x").unwrap();
        std::fs::write(o.join("options.txt"), "a:1").unwrap();
        std::fs::write(ap.join(".nova/instances.json"), json!([{"id": "abc", "name": "Mía", "mc": "1.21.1", "ld": "Fabric"}, {"id": "../../x", "name": "mala", "mc": "1"}]).to_string()).unwrap();
        let p = ap.join("PrismLauncher/instances/P1");
        std::fs::create_dir_all(p.join(".minecraft")).unwrap();
        std::fs::write(p.join("mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.20.1"},{"uid":"org.quiltmc.quilt-loader","version":"1"}]}"#).unwrap();
        let antes: Vec<_> = datos::recorrer(&ap).into_iter().map(|x| (x.0, x.2, x.3)).collect();
        let l = buscar(&ap, &d.path().join("casa"));
        assert_eq!(l.len(), 2, "{l:?}");
        assert_eq!((&l[0]["name"], &l[0]["worlds"]), (&json!("Mía"), &json!(1)));
        let r = c.importar(&l, l[0]["dir"].as_str().unwrap()).unwrap();
        assert!(c.dir_ins(r["ins"]["id"].as_str().unwrap()).join("saves/mundo/level.dat").exists());
        assert!(c.importar(&l, l[1]["dir"].as_str().unwrap()).unwrap_err().msg.contains("Quilt"));
        assert!(c.importar(&l, "C:/Windows").is_err());
        assert_eq!(antes, datos::recorrer(&ap).into_iter().map(|x| (x.0, x.2, x.3)).collect::<Vec<_>>());
    }
}
