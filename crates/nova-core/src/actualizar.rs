//! Actualizaciones del launcher desde sus versiones publicadas en GitHub.
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::{bail, candado, datos, nova, Core};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const API: &str = "https://api.github.com/repos/JustMarcoDev/nova-launcher-rust/releases?per_page=30";
const BASE: &str = "https://github.com/JustMarcoDev/nova-launcher-rust/releases/download/";

#[derive(Default)]
pub struct Memoria(Mutex<Value>);

struct Nueva {
    version: String,
    url: String,
    sha256: String,
    notas: String,
}
/// La versión más nueva de las publicadas, si es mayor que la actual. Sin huella publicada no se ofrece.
fn elegir(l: &Value, actual: &str, beta: bool) -> Option<Nueva> {
    l.as_array()?.iter().filter(|r| r["draft"] != true && (beta || r["prerelease"] != true)).filter_map(|r| {
        let v = r["tag_name"].as_str()?.trim_start_matches('v');
        nova::version(v)?;
        let a = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(".exe")))?;
        let h = a["digest"].as_str()?.strip_prefix("sha256:").filter(|h| h.len() == 64)?;
        let u = a["browser_download_url"].as_str().filter(|u| u.starts_with(BASE))?;
        Some(Nueva { version: v.into(), url: u.into(), sha256: h.to_lowercase(), notas: r["body"].as_str().unwrap_or("").chars().take(4000).collect() })
    }).filter(|n| nova::comparar(&n.version, actual).is_gt()).max_by(|a, b| nova::comparar(&a.version, &b.version))
}

/// Cambia el programa por el nuevo. Windows no deja borrar un .exe abierto, pero sí cambiarle el nombre.
fn cambiar(exe: &Path, nuevo: &Path) -> Result<()> {
    let viejo = datos::con_sufijo(exe, ".old");
    let _ = std::fs::remove_file(&viejo);
    std::fs::rename(exe, &viejo).map_err(|e| Error::from(e).con("No se puede cambiar el programa en esta carpeta"))?;
    if let Err(e) = std::fs::copy(nuevo, exe) {
        let _ = std::fs::remove_file(exe);
        std::fs::rename(&viejo, exe)?;
        return Err(e.into());
    }
    let _ = std::fs::remove_file(nuevo);
    Ok(())
}

impl Core {
    pub fn ver_actualizacion(&self) -> Value {
        Some(candado(&self.actualizacion.0).clone()).filter(Value::is_object).unwrap_or(json!({"s": "idle"}))
    }
    fn poner_actualizacion(&self, v: Value) {
        *candado(&self.actualizacion.0) = v.clone();
        self.host.emitir("upd:state", v);
    }
    fn f_nuevo(&self) -> PathBuf {
        self.root.join("cache").join("update.exe")
    }
    /// Busca una versión nueva y la descarga. Instalarla es siempre cosa de la persona (o del ajuste que lo permite).
    pub fn buscar_version(self: &Arc<Self>) -> Value {
        let Some(_t) = self.turno("actualizar") else { return self.ver_actualizacion() };
        if self.ver_actualizacion()["s"] == "ready" {
            return self.ver_actualizacion();
        }
        self.poner_actualizacion(json!({"s": "checking"}));
        let r = (|| -> Result<Value> {
            let l = crate::red::leer(self.red.http.get(API).header("Accept", "application/vnd.github+json").timeout(Duration::from_secs(10)).send()?)?;
            let Some(n) = elegir(&l, env!("CARGO_PKG_VERSION"), self.cfg()["channel"] == "beta") else { return Ok(json!({"s": "none"})) };
            self.poner_actualizacion(json!({"s": "downloading", "v": n.version, "p": 0}));
            let f = self.f_nuevo();
            let c = self.clone();
            let v = n.version.clone();
            let ult = std::sync::atomic::AtomicU64::new(0);
            let avance = move |a: u64, b: u64| {
                let p = a * 100 / b.max(1);
                if ult.swap(p, std::sync::atomic::Ordering::Relaxed) != p {
                    c.poner_actualizacion(json!({"s": "downloading", "v": v, "p": p}));
                }
            };
            self.bajar(&n.url, &f, Opc { avance: Some(&avance), ..Default::default() })?;
            if datos::huella_archivo::<sha2::Sha256>(&f)? != n.sha256 {
                let _ = std::fs::remove_file(&f);
                bail!("Archivo corrupto: la huella no coincide");
            }
            self.notificar("Actualización lista", &format!("Nova Launcher Rust {} está listo para instalarse", n.version));
            self.aviso_juego("update", &format!("Actualización lista · {}", n.version));
            Ok(json!({"s": "ready", "v": n.version, "sha256": n.sha256, "notes": n.notas}))
        })();
        let v = r.unwrap_or_else(|e| json!({"s": "error", "msg": e.msg.chars().take(80).collect::<String>()}));
        self.poner_actualizacion(v.clone());
        v
    }
    pub fn instalar_version(&self) -> Result<()> {
        let v = self.ver_actualizacion();
        let f = self.f_nuevo();
        if v["s"] != "ready" || !f.is_file() {
            bail!("No hay ninguna actualización lista");
        }
        if self.alguna_abierta() {
            bail!("Cierra Minecraft antes de actualizar");
        }
        // entre la descarga y este momento alguien pudo cambiar el archivo
        if v["sha256"].as_str() != Some(&datos::huella_archivo::<sha2::Sha256>(&f)?) {
            bail!("Archivo corrupto: la huella no coincide");
        }
        cambiar(&std::env::current_exe()?, &f)?;
        crate::perfiles::escribir_paso(&self.root, &self.perfil)?;
        self.host.reiniciar(vec![format!("--perfil={}", self.perfil)]);
        Ok(())
    }
    /// Al abrir: quita el programa anterior y mira si hay versión nueva; luego, cada hora.
    pub fn vigilar_versiones(self: &Arc<Self>) {
        if let Ok(e) = std::env::current_exe() {
            let _ = std::fs::remove_file(datos::con_sufijo(&e, ".old"));
        }
        let c = Arc::downgrade(self);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2500));
            while let Some(c) = c.upgrade() {
                c.buscar_version();
                drop(c);
                std::thread::sleep(Duration::from_secs(3600));
            }
        });
    }

    /// «programa»: solo quita el launcher; «cuentas»: también los datos, menos las cuentas de Microsoft; «todo»: todo.
    pub fn desinstalar(&self, modo: &str) -> Result<()> {
        if self.alguna_abierta() {
            bail!("Cierra Minecraft antes de desinstalar el launcher");
        }
        match modo {
            "programa" => {}
            "cuentas" => self.borrar_datos(true)?,
            "todo" => self.borrar_datos(false)?,
            _ => bail!("Opción no válida"),
        }
        self.host.quitar_programa()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cual_es_la_nueva() {
        let r = |t: &str, pre: bool, dig: &str| json!({"tag_name": t, "prerelease": pre, "assets": [{"name": "Nova.exe", "digest": dig, "browser_download_url": format!("{BASE}{t}/Nova.exe")}]});
        let h = format!("sha256:{}", "a".repeat(64));
        let l = json!([r("v1.0.1", false, &h), r("v1.2.0-beta.1", true, &h), r("v1.1.0", false, &h), r("v9.0.0", false, ""), r("raro", false, &h)]);
        assert_eq!(elegir(&l, "1.0.1", false).unwrap().version, "1.1.0");
        assert_eq!(elegir(&l, "1.0.1", true).unwrap().version, "1.2.0-beta.1");
        assert!(elegir(&l, "1.1.0", false).is_none());
    }
    #[test]
    fn cambiar_el_programa() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("Nova.exe"), d.path().join("n.exe"));
        std::fs::write(&a, "viejo").unwrap();
        std::fs::write(&b, "nuevo").unwrap();
        cambiar(&a, &b).unwrap();
        assert_eq!((std::fs::read(&a).unwrap(), b.exists()), (b"nuevo".to_vec(), false));
        assert!(cambiar(&a, &b).is_err());
        assert_eq!(std::fs::read(&a).unwrap(), b"nuevo", "si algo falla, el programa sigue ahí");
    }
}
