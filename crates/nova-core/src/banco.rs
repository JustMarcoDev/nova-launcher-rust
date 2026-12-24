//! «Probar rendimiento»: abre un mundo fijo con un recorrido de cámara fijo (lo hace el mod) en una instancia aparte y guarda el resultado.
use crate::error::{Error, Result};
use crate::juego::Pedido;
use crate::{bail, candado, datos, nova, sistema, Core};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

macro_rules! mundo {
    ($d:literal: $($f:literal),*) => { &[$(($f, include_bytes!(concat!("../recursos/banco/", $d, "/", $f)))),*] };
}
type Mundo = &'static [(&'static str, &'static [u8])];
const MUNDO: Mundo = mundo!("NovaBench": "level.dat");
const MUNDO_26: Mundo = mundo!("NovaBench26": "level.dat", "data/minecraft/world_gen_settings.dat");

#[derive(Default)]
pub struct Memoria(Mutex<Option<Prueba>>);
struct Prueba {
    de: String,
    id: String,
    mods: usize,
}

/// Por qué no se puede probar esta instancia; vacío si se puede.
fn motivo(i: &Value) -> String {
    let ld = i["ld"].as_str().unwrap_or("Vanilla");
    if !nova::VERSIONES.iter().any(|v| i["mc"] == *v) {
        format!("La prueba solo está disponible en Minecraft {} a {}", nova::VERSIONES[0], nova::VERSIONES[nova::VERSIONES.len() - 1])
    } else if ld != "Vanilla" && ld != "Fabric" {
        format!("La prueba solo funciona en instancias Vanilla o Fabric ({ld} no lleva el menú de Nova)")
    } else if i["noNova"] == true {
        "Esta instancia tiene el menú de Nova desactivado".into()
    } else {
        String::new()
    }
}
/// Consejos que el botón «Aplicar recomendaciones» sabe aplicar.
fn consejos(e: &Value, total_gb: u64) -> Vec<Value> {
    let n = |k: &str| e[k].as_f64().unwrap_or(0.0);
    let ram = n("ram").max(1.0);
    let heap = if n("heap") > 0.0 { n("heap") } else { ram * 1024.0 };
    let (u, mut o) = (n("ramUsed"), vec![]);
    if u > heap * 0.85 {
        let v = ((total_gb as f64 * 0.5).floor().max(2.0)).min((ram + 2.0).max((u / 1024.0 * 1.5).round() + 2.0));
        if v > ram {
            o.push(json!({"k": "ram", "v": v as u64, "txt": format!("Subir la RAM a {v} GB")}));
        }
    } else if heap > 6144.0 && u < heap * 0.3 {
        let v = ((u / 1024.0 * 2.0).round() + 2.0).max(4.0);
        if v < ram {
            o.push(json!({"k": "ram", "v": v as u64, "txt": format!("Bajar la RAM a {v} GB")}));
        }
    }
    if e["fpsMode"] != true && n("avg") < 60.0 {
        o.push(json!({"k": "fps", "v": 60, "txt": "Activar el Modo FPS (meta 60)"}));
    }
    o
}

impl Core {
    fn historial(&self) -> Vec<Value> {
        datos::leer_json(&self.root.join("bench.json")).and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }
    fn historial_de(&self, id: &str) -> Vec<Value> {
        self.historial().into_iter().filter(|e| e["ins"] == id).collect()
    }
    pub fn ver_banco(&self, id: &str) -> Result<Value> {
        let i = self.instancia(id)?;
        Ok(json!({"id": id, "mc": i["mc"], "ld": i["ld"], "why": motivo(&i), "history": self.historial_de(id), "busy": candado(&self.banco.0).is_some(), "sys": {"cpu": sistema::procesador(), "cores": std::thread::available_parallelism().map_or(1, |n| n.get()), "totalGb": sistema::ram_total_gb()}}))
    }
    pub fn borrar_banco(&self, id: &str) -> Result<()> {
        datos::guardar_json(&self.root.join("bench.json"), &self.historial().into_iter().filter(|e| e["ins"] != id).collect())
    }
    fn preparar_banco(&self, i: &Value) -> Result<(String, usize)> {
        let ld = if i["ld"] == "Fabric" { "Fabric" } else { "Vanilla" };
        let mc = i["mc"].as_str().unwrap_or("");
        let id: String = format!("nova-bench-{}-{}", mc.replace('.', "_"), ld.to_lowercase());
        let mut b = json!({"id": id, "name": "Nova Benchmark", "mc": mc, "type": i["type"], "ld": ld, "hidden": true, "bench": true, "fapi": 1, "owner": self.perfil});
        for k in ["ram", "jvmPreset", "javaPath", "gcOff", "gpu"].into_iter().chain((ld == "Fabric").then_some("loaderVersion")) {
            if !i[k].is_null() {
                b[k] = i[k].clone();
            }
        }
        self.cambiar_instancias(|l| {
            l.retain(|x| x["id"] != id);
            l.push(b);
            Ok(())
        })?;
        let (d, o) = (self.dir_ins(&id), self.dir_ins(i["id"].as_str().unwrap_or("x")));
        std::fs::create_dir_all(&d)?;
        // nunca se tocan los mundos ni la configuración de la instancia que se prueba: solo se copian sus mods
        datos::borrar(&d.join("mods"))?;
        let mut n = 0;
        if ld == "Fabric" {
            std::fs::create_dir_all(d.join("mods"))?;
            for f in datos::nombres(&o.join("mods")).iter().filter(|f| f.to_lowercase().ends_with(".jar") && !f.to_lowercase().starts_with("nova-menu")) {
                std::fs::copy(o.join("mods").join(f), d.join("mods").join(f))?;
                n += 1;
            }
        }
        let w = d.join("saves/NovaBench");
        datos::borrar(&w)?;
        for (f, b) in if mc.starts_with("26.") { MUNDO_26 } else { MUNDO } {
            let p = w.join(f);
            std::fs::create_dir_all(p.parent().unwrap_or(Path::new("")))?;
            std::fs::write(p, b)?;
        }
        // opciones fijas: así dos pruebas se pueden comparar
        const FIJAS: [(&str, &str); 10] = [("pauseOnLostFocus", "false"), ("enableVsync", "false"), ("maxFps", "260"), ("tutorialStep", "none"), ("onboardAccessibility", "false"), ("skipMultiplayerWarning", "true"), ("joinedFirstServer", "true"), ("renderDistance", "12"), ("simulationDistance", "10"), ("graphicsMode", "1")];
        let t = std::fs::read_to_string(d.join("options.txt")).unwrap_or_default();
        let t: String = t.lines().filter(|l| !l.is_empty() && !FIJAS.iter().any(|f| l.split(':').next() == Some(f.0))).map(|l| format!("{l}\n")).chain(FIJAS.iter().map(|f| format!("{}:{}\n", f.0, f.1))).collect();
        std::fs::write(d.join("options.txt"), t)?;
        Ok((id, n))
    }
    pub fn probar_rendimiento(self: &Arc<Self>, id: &str) -> Result<Value> {
        if self.apagado("bench") {
            bail!("La prueba de rendimiento está desactivada por ahora");
        }
        if self.alguna_abierta() {
            bail!("Cierra Minecraft antes de probar el rendimiento");
        }
        let i = self.instancia(id)?;
        let m = motivo(&i);
        if !m.is_empty() {
            bail!("{m}");
        }
        {
            let mut g = candado(&self.banco.0);
            if g.is_some() {
                bail!("Ya hay una prueba en marcha");
            }
            *g = Some(Prueba { de: id.into(), id: String::new(), mods: 0 });
        }
        let (bid, mods) = self.preparar_banco(&i).inspect_err(|_| *candado(&self.banco.0) = None)?;
        *candado(&self.banco.0) = Some(Prueba { de: id.into(), id: bid.clone(), mods });
        let c = self.clone();
        std::thread::spawn(move || {
            let r = c.jugar(Pedido { id: bid.clone(), mundo: Some("NovaBench".into()), extra: vec!["-Dnova.bench=true".into()], sin_recuperar: true, ..Default::default() });
            if r["ok"] != true {
                return c.acabar_banco(Err(format!("No se pudo iniciar Minecraft para la prueba: {}", r["error"].as_str().unwrap_or(""))));
            }
            let t = Instant::now();
            while c.abierta(&bid) {
                if t.elapsed() > Duration::from_secs(480) {
                    c.cerrar_juego(&bid);
                    return c.acabar_banco(Err("Se agotó el tiempo de la prueba (8 min)".into()));
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            std::thread::sleep(Duration::from_millis(1500));
            c.acabar_banco(Err("El juego se cerró antes de terminar la prueba".into()));
        });
        Ok(json!({"ok": true, "mods": mods}))
    }
    fn acabar_banco(&self, r: std::result::Result<Value, String>) {
        let Some(p) = candado(&self.banco.0).take() else { return };
        self.host.emitir("bench:done", match r {
            Ok(e) => json!({"ok": true, "id": p.de, "result": e, "history": self.historial_de(&p.de)}),
            Err(m) => json!({"ok": false, "id": p.de, "why": m}),
        });
    }
    /// Resultado que escribe el mod al terminar el recorrido.
    pub(crate) fn resultado_banco(&self, id: &str, j: &Value) {
        let (de, mods) = match &*candado(&self.banco.0) {
            Some(p) if p.id == id && j["avg"].as_f64().is_some_and(|x| x > 0.0) => (p.de.clone(), p.mods),
            _ => return,
        };
        let i = self.instancia(&de).unwrap_or(Value::Null);
        let mut e = json!({"t": datos::ahora_ms(), "ins": de, "insName": i["name"], "mc": i["mc"], "ld": i["ld"], "mods": mods, "ram": i["ram"].as_u64().filter(|r| *r > 0).or(self.cfg()["ram"].as_u64()).unwrap_or(4),
            "avg": j["avg"], "low1": j["low1"], "min": j["min"], "ramUsed": j["ram"], "heap": j["heap"], "frames": j["frames"], "secs": j["secs"], "view": j["view"], "sim": j["sim"], "fpsMode": j["fpsMode"] == true});
        e["recs"] = json!(consejos(&e, sistema::ram_total_gb()));
        let mut h = self.historial();
        h.push(e.clone());
        let sobran = h.iter().filter(|x| x["ins"] == de).count().saturating_sub(30);
        let mut k = 0;
        h.retain(|x| x["ins"] != de || { k += 1; k > sobran });
        let _ = datos::guardar_json(&self.root.join("bench.json"), &json!(h));
        self.acabar_banco(Ok(e));
    }
    pub fn aplicar_banco(&self, id: &str, t: Option<u64>) -> Result<Value> {
        let h = self.historial_de(id);
        let e = h.iter().find(|e| t.is_some_and(|t| e["t"] == t)).or(h.last()).ok_or_else(|| Error::new("No hay ninguna prueba de esta instancia"))?;
        let mut hecho = vec![];
        for r in e["recs"].as_array().into_iter().flatten() {
            match r["k"].as_str() {
                Some("ram") => drop(self.editar_instancia(id, &json!({"ram": r["v"]}))?),
                Some("fps") => drop(self.poner_menu(&json!({"fps": {"goal": r["v"]}}))?),
                _ => continue,
            }
            hecho.push(r["txt"].clone());
        }
        Ok(json!({"ok": true, "done": hecho}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    #[test]
    fn prueba_completa_sin_minecraft() {
        let (_d, c) = core();
        let i = c.nueva_instancia(&json!({"name": "A", "mc": "1.21.1", "ld": "Fabric", "ram": 4})).unwrap();
        let id = i["id"].as_str().unwrap();
        std::fs::create_dir_all(c.dir_ins(id).join("mods")).unwrap();
        for f in ["a.jar", "nova-menu-1.jar", "b.jar.disabled"] {
            std::fs::write(c.dir_ins(id).join("mods").join(f), "x").unwrap();
        }
        let (b, n) = c.preparar_banco(&i).unwrap();
        assert_eq!(n, 1);
        assert!(c.dir_ins(&b).join("saves/NovaBench/level.dat").is_file());
        assert!(c.listar_instancias().as_array().unwrap().len() == 1, "la de pruebas no se ve");
        *candado(&c.banco.0) = Some(Prueba { de: id.into(), id: b.clone(), mods: n });
        c.resultado_banco("otra", &json!({"avg": 50}));
        c.resultado_banco(&b, &json!({"avg": 42.5, "low1": 20, "ram": 3900, "heap": 4096}));
        assert_eq!(c.ver_banco(id).unwrap()["history"][0]["avg"], 42.5);
        assert!(!c.ver_banco(id).unwrap()["busy"].as_bool().unwrap());
        assert!(!c.aplicar_banco(id, None).unwrap()["done"].as_array().unwrap().is_empty());
        assert_eq!(c.menu()["fps"]["goal"], 60);
        c.borrar_banco(id).unwrap();
        assert!(c.aplicar_banco(id, None).is_err());
    }
    #[test]
    fn cuando_se_puede() {
        assert!(motivo(&json!({"mc": "26.1", "ld": "Vanilla"})).is_empty());
        for i in [json!({"mc": "1.12.2"}), json!({"mc": "1.21", "ld": "Forge"}), json!({"mc": "1.21", "noNova": true})] {
            assert!(!motivo(&i).is_empty(), "{i}");
        }
    }
}
