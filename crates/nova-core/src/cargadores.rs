//! Fabric, Forge y NeoForge: qué versiones hay y cómo se instalan.
use crate::bail;
use crate::datos::{self, segura, Huella};
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::sistema::orden;
use crate::versiones::{librerias, maven};
use crate::{version_ok, Core};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const CARGADORES: [&str; 3] = ["Fabric", "Forge", "NeoForge"];

/// Comienzos de versión de NeoForge que corresponden a una de Minecraft (1.21.1 → «21.1.»; 26.1 → «26.1.0.» o «26.1.»).
fn prefijos_neo(mc: &str) -> Vec<String> {
    let p: Vec<&str> = mc.split('.').collect();
    let x = |i: usize| p.get(i).copied().unwrap_or("0");
    if x(0) == "1" { vec![format!("{}.{}.", x(1), x(2))] } else { vec![format!("{}.{}.{}.", x(0), x(1), x(2)), format!("{}.{}.", x(0), x(1))] }
}
fn versiones_xml(t: &str) -> Vec<String> {
    t.split("<version>").skip(1).filter_map(|x| x.split("</version>").next()).map(|x| x.trim().to_string()).filter(|v| version_ok(v)).collect()
}
fn dir_de(ld: &str, mc: &str, v: &str) -> String {
    if ld == "Forge" { format!("{mc}-forge-{v}") } else { format!("neoforge-{v}") }
}

impl Core {
    /// Versiones de un cargador para una de Minecraft, la más nueva primero.
    pub fn lista_cargador(&self, ld: &str, mc: &str) -> Result<Vec<Value>> {
        if !version_ok(mc) {
            bail!("Versión no válida");
        }
        let v = match ld {
            "Fabric" => self.red.json(&format!("https://meta.fabricmc.net/v2/versions/loader/{}", crate::red::cod(mc))).map(|l| {
                l.as_array().into_iter().flatten().filter(|x| x["loader"]["version"].as_str().is_some_and(version_ok)).map(|x| json!({"v": x["loader"]["version"], "stable": x["loader"]["stable"] == true})).collect()
            }),
            "Forge" => self.red.texto("https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml").map(|x| {
                let p = format!("{mc}-");
                versiones_xml(&x).iter().rev().filter_map(|v| v.strip_prefix(&p)).map(|v| json!({"v": v, "stable": true})).collect()
            }),
            "NeoForge" => self.red.json("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge").map(|x| {
                let p = prefijos_neo(mc);
                let a: Vec<&str> = x["versions"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|v| version_ok(v) && p.iter().any(|c| v.starts_with(c.as_str()))).collect();
                a.iter().rev().map(|v| json!({"v": v, "stable": !v.contains("alpha") && !v.contains("beta")})).collect()
            }),
            _ => return Ok(vec![]),
        };
        v.map_err(|e| Error::new(format!("No se pudo cargar la lista de versiones de {ld} ({}). Comprueba tu conexión.", e.msg)))
    }
    fn elegir_cargador(&self, ld: &str, mc: &str) -> Result<String> {
        let l = self.lista_cargador(ld, mc)?;
        let v = |x: &Value| x["v"].as_str().unwrap_or("").to_string();
        if ld == "Forge" {
            // la recomendada por Forge; las antiguas llevan un añadido («10.13.4.1614-1.7.10»), por eso se busca en la lista
            if let Ok(p) = self.red.json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json") {
                let r = p["promos"][format!("{mc}-recommended")].as_str().or(p["promos"][format!("{mc}-latest")].as_str());
                if let Some(x) = r.and_then(|r| l.iter().map(&v).find(|x| x == r || x.starts_with(&format!("{r}-")))) {
                    return Ok(x);
                }
            }
        }
        l.iter().find(|x| x["stable"] == true).or(l.first()).map(v).ok_or_else(|| Error::new(format!("{ld} no es compatible con Minecraft {mc}")))
    }

    /// Instala el cargador si hace falta y devuelve el nombre de su carpeta en `versions`.
    pub fn instalar_cargador(&self, ld: &str, mc: &str, pedida: &str, java: &Path, avance: &(dyn Fn(u64, u64) + Sync)) -> Result<String> {
        if !version_ok(mc) || (!pedida.is_empty() && !version_ok(pedida)) {
            bail!("Versión no válida");
        }
        if ld == "Fabric" { self.fabric(mc, pedida) } else { self.forge(ld, mc, pedida, java, avance) }
    }

    fn fabric(&self, mc: &str, pedida: &str) -> Result<String> {
        self.estado("Preparando Fabric…");
        let v = if pedida.is_empty() {
            match self.elegir_cargador("Fabric", mc) {
                Ok(v) => v,
                // sin conexión vale el que ya esté instalado
                Err(e) => return self.instalado(|d| d.starts_with("fabric-loader-") && d.ends_with(&format!("-{mc}"))).ok_or(e),
            }
        } else {
            pedida.to_string()
        };
        let id = format!("fabric-loader-{v}-{mc}");
        if datos::leer_json(&self.ficha_de(&id)).is_none() {
            let p = self.red.json(&format!("https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json", crate::red::cod(mc), crate::red::cod(&v))).map_err(|e| e.con(&format!("No se pudo preparar Fabric {v}")))?;
            if !p["mainClass"].is_string() {
                bail!("Fabric {v} no es compatible con Minecraft {mc}");
            }
            datos::guardar_json(&self.ficha_de(&id), &p)?;
        }
        Ok(id)
    }

    fn instalado(&self, f: impl Fn(&str) -> bool) -> Option<String> {
        let mut v = datos::carpetas(&self.dir_versiones());
        v.sort();
        v.into_iter().rev().find(|d| f(d) && self.cargador_entero(d))
    }
    /// La ficha está y también los archivos que solo sabe crear el instalador.
    fn cargador_entero(&self, id: &str) -> bool {
        datos::leer_json(&self.ficha_de(id)).and_then(|f| librerias(&f, &self.root.join("libraries")).ok()).is_some_and(|l| l.locales.iter().all(|x| x.is_file()))
    }

    fn forge(&self, ld: &str, mc: &str, pedida: &str, java: &Path, avance: &(dyn Fn(u64, u64) + Sync)) -> Result<String> {
        let v = if pedida.is_empty() {
            let neo = prefijos_neo(mc);
            if let Some(id) = self.instalado(|d| if ld == "Forge" { d.starts_with(&format!("{mc}-forge-")) } else { neo.iter().any(|c| d.starts_with(&format!("neoforge-{c}"))) }) {
                return Ok(id);
            }
            self.elegir_cargador(ld, mc)?
        } else {
            pedida.to_string()
        };
        let id = dir_de(ld, mc, &v);
        if self.cargador_entero(&id) {
            return Ok(id);
        }
        self.estado(format!("Descargando instalador de {ld}…"));
        let url = if ld == "Forge" {
            format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{mc}-{v}/forge-{mc}-{v}-installer.jar")
        } else {
            format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{v}/neoforge-{v}-installer.jar")
        };
        // el instalador es un programa que se va a ejecutar: sin su huella no se usa
        let h = self.red.texto(&format!("{url}.sha1")).map_err(|e| e.con(&format!("No se pudo comprobar el instalador de {ld} {v}")))?;
        let h = Huella::de(Some(h.trim()), None).ok_or_else(|| Error::new(format!("La huella del instalador de {ld} no es válida")))?;
        let dir = self.root.join("cache").join("instaladores");
        std::fs::create_dir_all(&dir)?;
        let jar = dir.join(format!("{id}.jar"));
        self.bajar(&url, &jar, Opc { huella: Some(h), avance: Some(avance), ..Default::default() })?;
        self.estado(format!("Instalando {ld} (puede tardar un par de minutos)…"));
        let r = match self.forge_antiguo(&jar, &id) {
            Ok(true) => Ok(()),
            Ok(false) => self.ejecutar_instalador(ld, &jar, &dir, java),
            Err(e) => Err(e),
        };
        let _ = std::fs::remove_file(&jar);
        r?;
        if self.cargador_entero(&id) {
            return Ok(id);
        }
        bail!("El instalador de {ld} terminó, pero faltan archivos. Prueba con otra versión de {ld}")
    }

    fn ejecutar_instalador(&self, ld: &str, jar: &Path, dir: &Path, java: &Path) -> Result<()> {
        // el instalador se niega a trabajar si no ve el archivo del launcher oficial
        let lp = self.root.join("launcher_profiles.json");
        if !lp.exists() {
            std::fs::write(&lp, "{\"profiles\":{}}")?;
        }
        let o = orden(java).arg("-jar").arg(jar).arg("--installClient").arg(&self.root).current_dir(dir).stdin(std::process::Stdio::null()).output().map_err(|e| Error::from(e).con("No se pudo abrir Java"))?;
        if !o.status.success() {
            let t = format!("{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            let l: Vec<&str> = t.lines().filter(|x| !x.trim().is_empty()).collect();
            let fin = l[l.len().saturating_sub(15)..].join("\n");
            self.log(format!("{fin}\n"));
            bail!("El instalador de {ld} falló: {}", l.last().map(|x| x.trim().chars().take(160).collect::<String>()).unwrap_or_default());
        }
        Ok(())
    }

    /// Los instaladores antiguos (hasta 1.12) no saben instalar sin ventana, pero llevan dentro la ficha y el jar: se copian y ya está.
    fn forge_antiguo(&self, jar: &Path, id: &str) -> Result<bool> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(jar)?)?;
        let mut t = String::new();
        match z.by_name("install_profile.json") {
            Ok(f) => f.take(8 << 20).read_to_string(&mut t)?,
            Err(_) => bail!("El instalador no es válido"),
        };
        let p: Value = serde_json::from_str(&t)?;
        if !p["versionInfo"].is_object() {
            return Ok(false);
        }
        let (ruta, _) = maven(p["install"]["path"].as_str().unwrap_or(""))?;
        let dest: PathBuf = segura(&self.root.join("libraries"), &ruta)?;
        if let Some(d) = dest.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = datos::con_sufijo(&dest, ".tmp");
        std::io::copy(&mut z.by_name(p["install"]["filePath"].as_str().unwrap_or(""))?, &mut std::fs::File::create(&tmp)?)?;
        datos::mover(&tmp, &dest)?;
        let mut f = p["versionInfo"].clone();
        f["id"] = json!(id);
        // el jar propio ya está copiado: se marca como local para que no se intente descargar
        for l in f["libraries"].as_array_mut().into_iter().flatten() {
            if l["name"] == p["install"]["path"] {
                l["downloads"] = json!({"artifact": {"path": ruta, "url": ""}});
            }
        }
        datos::guardar_json(&self.ficha_de(id), &f)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    use std::io::Write;

    #[test]
    fn neoforge_por_version() {
        assert_eq!(prefijos_neo("1.21.1"), ["21.1."]);
        assert_eq!(prefijos_neo("1.21"), ["21.0."]);
        assert_eq!(prefijos_neo("26.1"), ["26.1.0.", "26.1."]);
        assert_eq!(versiones_xml("<a><version>1.21-1</version><version>../x</version></a>"), ["1.21-1"]);
    }
    #[test]
    fn instalador_antiguo() {
        let (d, c) = core();
        let j = d.path().join("i.jar");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&j).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("install_profile.json", o).unwrap();
        z.write_all(json!({"install": {"path": "net.minecraftforge:forge:1.7.10-1", "filePath": "u.jar"}, "versionInfo": {"id": "x", "mainClass": "L", "inheritsFrom": "1.7.10", "libraries": [{"name": "net.minecraftforge:forge:1.7.10-1", "url": "http://files.minecraftforge.net/maven/"}]}}).to_string().as_bytes()).unwrap();
        z.start_file("u.jar", o).unwrap();
        z.write_all(b"jar").unwrap();
        z.finish().unwrap();
        assert!(c.forge_antiguo(&j, "1.7.10-forge-1").unwrap());
        assert!(c.cargador_entero("1.7.10-forge-1"));
        datos::borrar(&c.root.join("libraries")).unwrap();
        assert!(!c.cargador_entero("1.7.10-forge-1"), "si falta el jar hay que reinstalar");
        assert!(c.instalar_cargador("Fabric", "../..", "", Path::new("java"), &|_, _| {}).is_err());
    }
}
