//! Mundos de todas las instancias y copias de seguridad.
use crate::error::{Error, Result};
use crate::{bail, datos, nbt, sistema, Core};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// «20261224-101500», como las copias del Nova Launcher original.
fn sello() -> String {
    let h = sistema::hora();
    format!("{}{:02}{:02}-{:02}{:02}{:02}", h.0, h.1, h.2, h.3, h.4, h.5)
}
fn libre(d: &Path, n: &str) -> String {
    if !d.join(n).exists() { n.into() } else { (2..).map(|k| format!("{n} ({k})")).find(|x| !d.join(x).exists()).unwrap_or_default() }
}

/// Carpetas con `level.dat` dentro de un mapa descargado: a veces vienen uno o dos niveles más abajo.
fn buscar(d: &Path, hondo: u8) -> Vec<PathBuf> {
    if d.join("level.dat").is_file() {
        return vec![d.into()];
    }
    if hondo >= 3 {
        return vec![];
    }
    let mut n = datos::carpetas(d);
    n.sort();
    n.iter().filter(|n| *n != "__MACOSX").flat_map(|n| buscar(&d.join(n), hondo + 1)).collect()
}

const DIAS: [(&str, u64); 3] = [("daily", 1), ("3d", 3), ("weekly", 7)];
const DIA: u64 = 86_400_000;

impl Core {
    fn dir_mundo(&self, inst: &str, mundo: &str) -> Result<PathBuf> {
        self.instancia(inst)?;
        let d = datos::segura(&self.dir_ins(inst).join("saves"), mundo)?;
        if mundo.contains(['/', '\\']) || !d.join("level.dat").is_file() {
            bail!("Mundo no encontrado");
        }
        Ok(d)
    }
    /// Los mundos de todas las instancias. Solo se vuelve a leer un `level.dat` si cambió.
    pub fn mundos(&self) -> Value {
        let f = self.root.join("worlds-cache.json");
        let antes = datos::leer_json(&f).unwrap_or(Value::Null);
        let (mut cache, mut l) = (Map::new(), vec![]);
        for i in self.instancias().iter().filter(|i| i["hidden"] != true) {
            let id = i["id"].as_str().unwrap_or("");
            let sv = self.dir_ins(id).join("saves");
            for n in datos::carpetas(&sv) {
                let d = sv.join(&n);
                let lv = d.join("level.dat");
                let m = datos::mtime_ms(&lv);
                if m == 0 {
                    continue;
                }
                let k = format!("{id}/{n}");
                let w = Some(&antes[&k]).filter(|w| w["m"] == m).cloned().unwrap_or_else(|| {
                    let mut w = nbt::mundo(&std::fs::read(&lv).unwrap_or_default());
                    w["m"] = json!(m);
                    w
                });
                let icono = d.join("icon.png");
                l.push(json!({
                    "inst": id, "instName": i["name"], "mc": i["mc"], "qp": crate::juego::quick_play_mc(i["mc"].as_str().unwrap_or("")), "folder": n, "mode": w["mode"], "ver": w["ver"],
                    "name": w["name"].as_str().filter(|x| !x.is_empty()).unwrap_or(&n), "last": w["last"].as_u64().filter(|x| *x > 0).unwrap_or(m),
                    "icon": if icono.is_file() { icono.to_string_lossy().into_owned() } else { String::new() },
                }));
                cache.insert(k, w);
            }
        }
        let cache = Value::Object(cache);
        if cache != antes {
            let _ = datos::guardar_json(&f, &cache);
        }
        l.sort_by_key(|w| std::cmp::Reverse(w["last"].as_u64()));
        Value::Array(l)
    }
    /// Los de una instancia, con lo que ocupan.
    pub fn mundos_de(&self, id: &str) -> Result<Value> {
        self.instancia(id)?;
        let sv = self.dir_ins(id).join("saves");
        let mut l: Vec<_> = datos::carpetas(&sv).into_iter().filter_map(|n| {
            let m = datos::mtime_ms(&sv.join(&n).join("level.dat"));
            (m > 0).then(|| (m, json!({"name": n, "date": m, "size": datos::tamano(&sv.join(&n))})))
        }).collect();
        l.sort_by_key(|x| std::cmp::Reverse(x.0));
        Ok(l.into_iter().map(|x| x.1).collect())
    }
    pub fn abrir_mundo(&self, inst: &str, mundo: &str) -> Result<()> {
        self.host.abrir_carpeta(&self.dir_mundo(inst, mundo)?)
    }
    pub fn copiar_mundo(&self, de: &str, mundo: &str, a: &str) -> Result<String> {
        let o = self.dir_mundo(de, mundo)?;
        self.instancia(a)?;
        if self.abierta(de) {
            bail!("Cierra Minecraft antes de copiar un mundo");
        }
        let sv = self.dir_ins(a).join("saves");
        std::fs::create_dir_all(&sv)?;
        let n = libre(&sv, mundo);
        self.estado("Copiando mundo…");
        let r = datos::copiar_carpeta(&o, &sv.join(&n), &|_| true);
        self.estado("");
        r.map(|_| n)
    }
    pub fn tirar_mundo(&self, inst: &str, mundo: &str) -> Result<()> {
        let d = self.dir_mundo(inst, mundo)?;
        if self.abierta(inst) {
            bail!("Cierra Minecraft antes de borrar un mundo");
        }
        self.host.a_papelera(&d)
    }
    pub fn copia_de_mundo(&self, inst: &str, mundo: &str) -> Result<PathBuf> {
        self.dir_mundo(inst, mundo)?;
        let d = self.root.join("backups").join("mundos").join(inst);
        std::fs::create_dir_all(&d)?;
        let z = d.join(format!("{}__{}.zip", sello(), datos::nombre_seguro(mundo, "mundo")));
        self.estado("Haciendo copia del mundo…");
        let antes = format!("{mundo}/");
        let r = datos::comprimir(&z, &self.dir_ins(inst).join("saves"), &|x| x.replace('\\', "/").starts_with(&antes) && !x.ends_with("session.lock"));
        self.estado("");
        r.map(|()| z)
    }
    pub fn importar_mapas(&self, zips: &[PathBuf], id: &str) -> Result<Value> {
        self.instancia(id)?;
        let sv = self.dir_ins(id).join("saves");
        std::fs::create_dir_all(&sv)?;
        let mut n = vec![];
        self.estado("Importando mapa…");
        let r = zips.iter().try_for_each(|z| {
            let t = self.temporal()?;
            datos::descomprimir(z, &t.0)?;
            for w in buscar(&t.0, 0) {
                let b = if w == t.0 { z.file_stem() } else { w.file_name() }.map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                let x = libre(&sv, &datos::nombre_seguro(&b, "Mapa"));
                datos::copiar_carpeta(&w, &sv.join(&x), &|_| true)?;
                n.push(x);
            }
            Ok::<_, Error>(())
        });
        self.estado("");
        r?;
        if n.is_empty() {
            bail!("No se encontró ningún mundo dentro del .zip (debe contener level.dat)");
        }
        Ok(json!({"names": n}))
    }

    // ---- copias de todos los mundos de una instancia ----
    fn dir_copias(&self, id: &str) -> PathBuf {
        self.root.join("backups").join(id)
    }
    pub fn copias(&self, id: &str) -> Vec<Value> {
        let d = self.dir_copias(id);
        let mut l: Vec<_> = datos::nombres(&d).into_iter().filter(|n| n.ends_with(".zip")).map(|n| {
            let motivo = n.trim_end_matches(".zip").split_once("__").map_or(n.as_str(), |x| x.1).replace('-', " ");
            let p = d.join(&n);
            (datos::mtime_ms(&p), json!({"file": n, "date": datos::mtime_ms(&p), "size": std::fs::metadata(&p).map_or(0, |m| m.len()), "auto": motivo == "automatica", "reason": motivo}))
        }).collect();
        l.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1["file"].as_str().cmp(&a.1["file"].as_str())));
        l.into_iter().map(|x| x.1).collect()
    }
    /// Copia los mundos. `forzar`: aunque haya otra de hace menos de 10 minutos o estén apagadas en Ajustes.
    pub fn copiar_mundos(&self, id: &str, motivo: &str, forzar: bool) -> Result<Option<String>> {
        let cfg = self.cfg();
        let dir = self.dir_ins(id);
        if !forzar && cfg["autoBackup"] == false || datos::nombres(&dir.join("saves")).is_empty() {
            return Ok(None);
        }
        let l = self.copias(id);
        if !forzar && l.first().is_some_and(|x| datos::ahora_ms() < x["date"].as_u64().unwrap_or(0) + 600_000) {
            return Ok(None);
        }
        let d = self.dir_copias(id);
        std::fs::create_dir_all(&d)?;
        let s = datos::slug(motivo);
        let n = format!("{}__{}.zip", sello(), if s.is_empty() { "manual" } else { &s });
        datos::comprimir(&d.join(&n), &dir, &|x| (x.starts_with("saves/") || x.starts_with("saves\\")) && !x.ends_with("session.lock"))?;
        // las programadas y las hechas a mano se cuentan aparte: unas nunca borran a las otras
        let auto = motivo == "automatica";
        let max = if auto { self.instancia(id)?["bkMax"].as_u64().unwrap_or(5) } else { cfg["backupKeep"].as_u64().or(cfg["backupKeep"].as_str().and_then(|x| x.parse().ok())).unwrap_or(8) }.max(1);
        for x in self.copias(id).iter().filter(|x| x["auto"] == auto).skip(max as usize) {
            let _ = std::fs::remove_file(d.join(x["file"].as_str().unwrap_or("")));
        }
        Ok(Some(n))
    }
    fn copia(&self, id: &str, f: &str) -> Result<PathBuf> {
        self.instancia(id)?;
        let p = self.dir_copias(id).join(f);
        if !f.ends_with(".zip") || f.contains(['/', '\\', ':']) || !p.is_file() {
            bail!("Copia no encontrada");
        }
        Ok(p)
    }
    pub fn copia_manual(&self, id: &str) -> Result<Value> {
        self.instancia(id)?;
        self.estado("Copiando mundos…");
        let r = self.copiar_mundos(id, "manual", true);
        self.estado("");
        Ok(json!(r?))
    }
    pub fn restaurar_copia(&self, id: &str, f: &str) -> Result<()> {
        let z = self.copia(id, f)?;
        if self.abierta(id) {
            bail!("Cierra Minecraft antes de restaurar");
        }
        self.estado("Restaurando mundos…");
        let r = (|| {
            // primero se saca entera a un lado: si está dañada, los mundos de ahora no se tocan
            let t = self.temporal()?;
            datos::descomprimir(&z, &t.0)?;
            if !t.0.join("saves").is_dir() {
                bail!("La copia no contiene mundos");
            }
            self.copiar_mundos(id, "antes de restaurar", true)?;
            let sv = self.dir_ins(id).join("saves");
            datos::borrar(&sv)?;
            datos::copiar_carpeta(&t.0.join("saves"), &sv, &|_| true)?;
            Ok(())
        })();
        self.estado("");
        r
    }
    pub fn borrar_copia(&self, id: &str, f: &str) -> Result<()> {
        Ok(std::fs::remove_file(self.copia(id, f)?)?)
    }
    pub fn abrir_copias(&self, id: &str) -> Result<()> {
        self.instancia(id)?;
        let d = self.dir_copias(id);
        std::fs::create_dir_all(&d)?;
        self.host.abrir_carpeta(&d)
    }
    /// Copias programadas que tocan ya. Nunca con esa instancia abierta.
    pub fn copias_pendientes(&self) {
        let Some(_t) = self.turno("copias programadas") else { return };
        for i in self.instancias().iter().filter(|i| i["hidden"] != true) {
            let id = i["id"].as_str().unwrap_or("");
            let Some(d) = DIAS.iter().find(|d| i["bkFreq"] == d.0).filter(|_| !self.abierta(id)) else { continue };
            let ult = self.copias(id).iter().find(|x| x["auto"] == true).and_then(|x| x["date"].as_u64()).unwrap_or(0);
            if datos::ahora_ms() + 3_600_000 < ult + d.1 * DIA {
                continue;
            }
            if let Ok(Some(_)) = self.copiar_mundos(id, "automatica", true) {
                self.host.emitir("bk:auto", json!({"id": id, "name": i["name"]}));
                self.aviso_juego("backup", &format!("Copia de seguridad hecha · {}", i["name"].as_str().unwrap_or("")));
            }
        }
    }
    pub fn programar_copias(self: &Arc<Self>, dentro_de: Duration) {
        let c = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(dentro_de);
            c.copias_pendientes();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    const NIVEL: &[u8] = include_bytes!("../recursos/banco/NovaBench/level.dat");

    fn con_mundo(c: &Core, n: &str) -> String {
        let i = c.agregar_instancia(json!({"name": n, "mc": "1.21.1"}).as_object().unwrap().clone()).unwrap();
        let id = i["id"].as_str().unwrap().to_string();
        let d = c.dir_ins(&id).join("saves").join("Mío");
        std::fs::create_dir_all(d.join("region")).unwrap();
        std::fs::write(d.join("level.dat"), NIVEL).unwrap();
        std::fs::write(d.join("region/r.0.0.mca"), "bloques").unwrap();
        id
    }
    #[test]
    fn copiar_restaurar_e_importar() {
        let (_d, c) = core();
        let (a, b) = (con_mundo(&c, "A"), con_mundo(&c, "B"));
        assert_eq!(c.mundos().as_array().unwrap().len(), 2);
        assert_eq!(c.copiar_mundo(&a, "Mío", &b).unwrap(), "Mío (2)");
        assert!(c.copiar_mundo(&a, "../saves/Mío", &b).is_err());
        let f = c.copiar_mundos(&a, "manual", true).unwrap().unwrap();
        assert!(c.copiar_mundos(&a, "antes de actualizar", false).unwrap().is_none(), "hay una reciente");
        let r = c.dir_ins(&a).join("saves/Mío/region/r.0.0.mca");
        std::fs::write(&r, "roto").unwrap();
        c.restaurar_copia(&a, &f).unwrap();
        assert_eq!(std::fs::read_to_string(&r).unwrap(), "bloques");
        assert!(c.copias(&a).iter().any(|x| x["reason"] == "antes de restaurar"));
        assert!(c.borrar_copia(&a, "../../instances.json").is_err());
        let z = c.copia_de_mundo(&a, "Mío").unwrap();
        assert_eq!(c.importar_mapas(&[z], &b).unwrap()["names"], json!(["Mío (3)"]));
    }
    #[test]
    fn las_programadas_respetan_su_limite() {
        let (_d, c) = core();
        let a = con_mundo(&c, "A");
        c.actualizar_instancia(&a, json!({"bkFreq": "daily", "bkMax": 2}).as_object().unwrap().clone()).unwrap();
        c.copiar_mundos(&a, "manual", true).unwrap();
        c.copias_pendientes();
        c.copias_pendientes();
        let l = c.copias(&a);
        assert_eq!((l.len(), l.iter().filter(|x| x["auto"] == true).count()), (2, 1));
    }
}
