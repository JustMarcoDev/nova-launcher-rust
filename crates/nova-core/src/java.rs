//! Java automático (Eclipse Temurin de Adoptium), uno por cada versión principal que pida Minecraft.
use crate::bail;
use crate::datos::{self, Huella};
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::sistema::orden;
use crate::Core;
use std::path::{Path, PathBuf};

fn buscar(d: &Path) -> Option<PathBuf> {
    datos::carpetas(d).into_iter().map(|x| d.join(x).join("bin").join("java.exe")).find(|j| j.is_file())
}
/// Versión principal de un Java instalado (8, 17, 21…); 0 si no se pudo saber.
pub fn version_de(j: &Path) -> u32 {
    let Ok(o) = orden(j).arg("-version").output() else { return 0 };
    leer_version(&format!("{}{}", String::from_utf8_lossy(&o.stderr), String::from_utf8_lossy(&o.stdout)))
}
fn leer_version(t: &str) -> u32 {
    let mut n = t.split("version \"").nth(1).unwrap_or("").split(|c: char| !c.is_ascii_digit()).map(|x| x.parse().unwrap_or(0));
    match n.next() {
        Some(1) => n.next().unwrap_or(0),
        x => x.unwrap_or(0),
    }
}

impl Core {
    /// Java para una versión principal. Con ruta propia (instancia o ajustes) se usa esa; si no, el automático.
    pub fn java(&self, mayor: u32, propio: &str) -> Result<PathBuf> {
        let propio = propio.trim();
        if !propio.is_empty() {
            let p = PathBuf::from(propio);
            if !p.is_file() {
                bail!("No se encuentra Java en «{propio}». Deja la ruta vacía para usar el automático");
            }
            return Ok(p);
        }
        let d = self.root.join("java").join(mayor.to_string());
        if let Some(j) = buscar(&d) {
            return Ok(j);
        }
        self.estado(format!("Descargando Java {mayor}…"));
        // Adoptium no publica todas las versiones intermedias (Minecraft 1.17 pide Java 16): sirve la siguiente estable
        let pedir = |m: u32| self.red.json(&format!("https://api.adoptium.net/v3/assets/latest/{m}/hotspot?architecture=x64&image_type=jre&os=windows&vendor=eclipse"));
        let mut a = pedir(mayor);
        if mayor == 16 && !a.as_ref().is_ok_and(|x| x[0]["binary"].is_object()) {
            a = pedir(17);
        }
        let a = a.map_err(|e| e.con(&format!("No se pudo descargar Java {mayor}")))?;
        let p = &a[0]["binary"]["package"];
        let (Some(u), Some(h)) = (p["link"].as_str(), p["checksum"].as_str().filter(|h| h.len() == 64)) else { bail!("No hay Java {mayor} para este PC") };
        let tmp = self.root.join("java").join(format!(".{mayor}.tmp"));
        datos::borrar(&tmp)?;
        let z = self.root.join("java").join(format!("{mayor}.zip"));
        let r = (|| -> Result<()> {
            self.bajar(u, &z, Opc { huella: Some(Huella::Sha256(h.into())), avance: Some(&|a, b| self.progreso(a, b)), ..Default::default() })?;
            self.estado(format!("Instalando Java {mayor}…"));
            datos::descomprimir(&z, &tmp)?;
            if buscar(&tmp).is_none() {
                bail!("El Java descargado no está completo");
            }
            datos::borrar(&d)?;
            datos::mover(&tmp, &d)
        })();
        self.progreso(0, 0);
        let _ = std::fs::remove_file(&z);
        let _ = datos::borrar(&tmp);
        r?;
        buscar(&d).ok_or_else(|| Error::new(format!("No se pudo instalar Java {mayor}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versiones() {
        assert_eq!(leer_version("openjdk version \"21.0.4\" 2024-07-16 LTS"), 21);
        assert_eq!(leer_version("java version \"1.8.0_392\""), 8);
        assert_eq!(leer_version("openjdk version \"25\" 2025"), 25);
        assert_eq!(leer_version("nada"), 0);
    }
}
