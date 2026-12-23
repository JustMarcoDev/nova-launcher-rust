//! Núcleo de Nova Launcher, sin interfaz. La aplicación de ventana implementa [`Host`] y llama a [`ipc::atender`].
pub mod cargadores;
pub mod cuentas;
pub mod datos;
pub mod descargas;
pub mod diagnostico;
pub mod error;
pub mod errores;
pub mod imagenes;
pub mod importar;
pub mod instancias;
pub mod ipc;
pub mod java;
pub mod juego;
pub mod limpieza;
pub mod microsoft;
pub mod mods;
pub mod modpacks;
pub mod optimizar;
pub mod perfiles;
pub mod red;
pub mod registro;
pub mod sistema;
pub mod versiones;

use error::{Error, Result};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Lo que el núcleo pide a la ventana. Las pruebas usan uno de mentira.
pub trait Host: Send + Sync {
    /// Aviso a la interfaz (`status`, `progress`, `log`, `dq`, `running`, `crash`, `prep`).
    fn emitir(&self, canal: &str, datos: Value);
    fn notificar(&self, _titulo: &str, _texto: &str) {}
    fn abrir_carpeta(&self, _p: &Path) -> Result<()> {
        Ok(())
    }
    fn mostrar_archivo(&self, _p: &Path) -> Result<()> {
        Ok(())
    }
    fn abrir_enlace(&self, _u: &str) -> Result<()> {
        Ok(())
    }
    fn elegir_archivos(&self, _titulo: &str, _varios: bool, _tipo: &str, _ext: &[&str]) -> Vec<PathBuf> {
        vec![]
    }
    fn elegir_destino(&self, _titulo: &str, _nombre: &str, _tipo: &str, _ext: &str) -> Option<PathBuf> {
        None
    }
    fn copiar_texto(&self, _t: &str) -> Result<()> {
        Ok(())
    }
    fn ventana(&self, _a: Ventana) {}
    fn zoom(&self, _f: f64) {}
    fn acceso_directo(&self) -> Result<bool> {
        Ok(false)
    }
    /// Cierra el launcher y lo vuelve a abrir con estos argumentos.
    fn reiniciar(&self, _args: Vec<String>) {}
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ventana {
    Minimizar,
    Maximizar,
    Cerrar,
    Ocultar,
    Mostrar,
}

/// Hueco que solo puede ocupar una tarea a la vez; se libera solo, también si algo falla.
pub struct Turno<'a>(&'a Mutex<HashSet<String>>, String);
impl Drop for Turno<'_> {
    fn drop(&mut self) {
        candado(self.0).remove(&self.1);
    }
}

/// Un hilo que falla no debe dejar inservible el resto del launcher.
pub(crate) fn candado<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Core {
    pub root: PathBuf,
    pub perfil: String,
    pub pdir: PathBuf,
    pub host: Arc<dyn Host>,
    pub red: red::Red,
    pub dq: descargas::Cola,
    /// Instancias con Minecraft abierto → id del proceso.
    pub abiertas: Mutex<HashMap<String, u32>>,
    ocupado: Mutex<HashSet<String>>,
    /// Falta elegir perfil (o su PIN): mientras tanto no se atiende nada personal.
    pub bloqueado: AtomicBool,
    pub primera_vez: bool,
    disco: Mutex<()>,
    serie: AtomicU32,
    pub(crate) fallos_pin: Mutex<HashMap<String, (u32, u64)>>,
    pub(crate) preparadas: Mutex<HashSet<String>>,
    pub(crate) mods_cache: mods::Memoria,
    /// Preparar versiones escribe en carpetas comunes: de una en una.
    pub(crate) preparando: Mutex<()>,
}

impl Core {
    pub fn abrir(root: PathBuf, args: &[String], host: Arc<dyn Host>) -> Result<Arc<Core>> {
        let a = perfiles::arrancar(&root, args)?;
        let pdir = perfiles::carpeta(&root, &a.id);
        let primera_vez = !pdir.join("config.json").exists() && !root.join("instances.json").exists();
        let c = Core {
            red: red::Red::nueva(root.clone())?,
            dq: descargas::Cola::default(),
            root,
            perfil: a.id,
            pdir,
            host,
            abiertas: Default::default(),
            ocupado: Default::default(),
            bloqueado: AtomicBool::new(a.bloqueado),
            primera_vez,
            disco: Mutex::new(()),
            serie: AtomicU32::new(0),
            fallos_pin: Default::default(),
            preparadas: Default::default(),
            mods_cache: Default::default(),
            preparando: Default::default(),
        };
        c.dq.limite(c.cfg()["dlLimit"].as_f64().unwrap_or(0.0));
        Ok(Arc::new(c))
    }

    pub fn estado(&self, t: impl Into<String>) {
        self.host.emitir("status", json!(t.into()));
    }
    pub fn log(&self, t: impl Into<String>) {
        self.host.emitir("log", json!(t.into()));
    }
    pub fn progreso(&self, hecho: u64, total: u64) {
        self.host.emitir("progress", if total == 0 { Value::Null } else { json!({"task": hecho.min(total), "total": total}) });
    }
    pub fn notificar(&self, t: &str, x: &str) {
        if self.cfg()["notify"] != false {
            self.host.notificar(t, x);
        }
    }

    // ---- Ajustes del perfil ----
    fn f_cfg(&self) -> PathBuf {
        self.pdir.join("config.json")
    }
    pub fn cfg(&self) -> Value {
        let mut c = json!({"username": "Jugador", "ram": 4, "javaPath": "", "width": 1280, "height": 720, "fullscreen": false, "optimize": true, "closeOnLaunch": false, "cfKey": ""});
        if let Some(Value::Object(o)) = datos::leer_json(&self.f_cfg()) {
            c.as_object_mut().expect("es un objeto").extend(o);
        }
        c
    }
    /// Lee, cambia y guarda los ajustes sin que otro hilo se cuele en medio.
    pub fn cambiar_cfg(&self, f: impl FnOnce(&mut Value) -> Result<()>) -> Result<Value> {
        let _g = candado(&self.disco);
        let mut c = self.cfg();
        f(&mut c)?;
        datos::guardar_json(&self.f_cfg(), &c)?;
        Ok(c)
    }

    // ---- Instancias ----
    fn f_ins(&self) -> PathBuf {
        self.root.join("instances.json")
    }
    pub fn instancias(&self) -> Vec<Value> {
        match datos::leer_json(&self.f_ins()) {
            Some(Value::Array(a)) => a.into_iter().filter(|i| i["id"].as_str().is_some_and(id_ok) && i["mc"].is_string()).collect(),
            _ => vec![],
        }
    }
    pub fn cambiar_instancias<R>(&self, f: impl FnOnce(&mut Vec<Value>) -> Result<R>) -> Result<R> {
        let _g = candado(&self.disco);
        let mut l = self.instancias();
        let r = f(&mut l)?;
        datos::guardar_json(&self.f_ins(), &Value::Array(l))?;
        Ok(r)
    }
    pub fn instancia(&self, id: &str) -> Result<Value> {
        self.instancias().into_iter().find(|i| i["id"] == id).ok_or_else(|| Error::new("Instancia no encontrada"))
    }
    pub fn actualizar_instancia(&self, id: &str, cambios: Map<String, Value>) -> Result<Value> {
        self.cambiar_instancias(|l| {
            let i = l.iter_mut().find(|i| i["id"] == id).ok_or_else(|| Error::new("Instancia no encontrada"))?;
            i.as_object_mut().expect("las instancias son objetos").extend(cambios);
            Ok(i.clone())
        })
    }
    pub fn id_nuevo(&self) -> String {
        let n = self.serie.fetch_add(1, Ordering::Relaxed);
        format!("{:x}{:02x}", datos::ahora_ms(), n % 256)
    }
    pub fn agregar_instancia(&self, mut o: Map<String, Value>) -> Result<Value> {
        o.insert("id".into(), json!(self.id_nuevo()));
        o.insert("owner".into(), json!(self.perfil));
        self.cambiar_instancias(|l| {
            l.push(Value::Object(o));
            Ok(l.last().cloned().unwrap_or_default())
        })
    }
    /// Carpeta de una instancia. `id` siempre viene de `instances.json`, ya comprobado.
    pub fn dir_ins(&self, id: &str) -> PathBuf {
        self.root.join("instances").join(id)
    }

    pub fn abierta(&self, id: &str) -> bool {
        candado(&self.abiertas).contains_key(id)
    }
    pub fn alguna_abierta(&self) -> bool {
        !candado(&self.abiertas).is_empty()
    }
    /// Reserva una tarea; `None` si ya está en marcha.
    pub fn turno(&self, que: &str) -> Option<Turno<'_>> {
        candado(&self.ocupado).insert(que.into()).then(|| Turno(&self.ocupado, que.into()))
    }
}

fn id_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Versión de Minecraft o de cargador que llega de fuera y acaba siendo parte de una ruta.
pub fn version_ok(v: &str) -> bool {
    !v.is_empty() && v.len() <= 60 && !v.contains("..") && !v.ends_with(['.', ' ']) && v.chars().all(|c| c.is_ascii_alphanumeric() || "._-+ ".contains(c))
}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;
    #[derive(Default)]
    pub struct Mudo(pub Mutex<Vec<(String, Value)>>);
    impl Host for Mudo {
        fn emitir(&self, c: &str, d: Value) {
            candado(&self.0).push((c.into(), d));
        }
    }
    pub fn core() -> (tempfile::TempDir, Arc<Core>) {
        let d = tempfile::tempdir().unwrap();
        let c = Core::abrir(d.path().join("datos"), &[], Arc::new(Mudo::default())).unwrap();
        (d, c)
    }

    #[test]
    fn instancias_y_ajustes() {
        let (_d, c) = core();
        let i = c.agregar_instancia(json!({"name": "a", "mc": "1.21.1"}).as_object().unwrap().clone()).unwrap();
        let id = i["id"].as_str().unwrap();
        c.actualizar_instancia(id, json!({"ram": 6}).as_object().unwrap().clone()).unwrap();
        assert_eq!(c.instancia(id).unwrap()["ram"], 6);
        assert!(c.instancia("../x").is_err());
        // un id raro escrito a mano en el archivo no llega a convertirse en ruta
        datos::guardar_json(&c.root.join("instances.json"), &json!([{"id": "../..", "mc": "1"}])).unwrap();
        assert!(c.instancias().is_empty());
        c.cambiar_cfg(|x| {
            x["ram"] = json!(8);
            Ok(())
        })
        .unwrap();
        assert_eq!(c.cfg()["ram"], 8);
        let t = c.turno("a").unwrap();
        assert!(c.turno("a").is_none());
        drop(t);
        assert!(c.turno("a").is_some());
    }
    #[test]
    fn versiones_como_ruta() {
        for v in ["1.21.1", "25w02a", "1.21-pre1", "1.14 Pre-Release 1", "26.1", "21.1.77"] {
            assert!(version_ok(v), "{v}");
        }
        for v in ["", "..", "../x", "a/b", "a\\b", "C:x", "1."] {
            assert!(!version_ok(v), "{v}");
        }
    }
}
