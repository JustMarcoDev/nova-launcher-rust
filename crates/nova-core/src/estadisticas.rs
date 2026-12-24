//! Tiempo de juego: cada partida (instancia, versión, servidor, inicio y duración) en `stats.json`, y las capturas.
use crate::error::Result;
use crate::{bail, candado, cuentas, datos, perfiles, Core};
use serde_json::{json, Value};
use std::path::PathBuf;

fn es_captura(f: &str) -> bool {
    let f = f.to_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|e| f.ends_with(e))
}

impl Core {
    pub fn partidas(&self) -> Value {
        datos::leer_json(&self.pdir.join("stats.json")).filter(|d| d["sessions"].is_array() && d["rst"] == 3).unwrap_or(json!({"v": 1, "rst": 3, "sessions": [], "before": []}))
    }
    fn cambiar_partidas(&self, f: impl FnOnce(&mut Vec<Value>)) {
        let _g = candado(&self.cuenta_partidas);
        let mut d = self.partidas();
        if let Some(l) = d["sessions"].as_array_mut() {
            f(l);
            let n = l.len().saturating_sub(5000);
            l.drain(..n);
        }
        let _ = datos::guardar_json(&self.pdir.join("stats.json"), &d);
    }
    pub fn empieza_partida(&self, ins: &Value, servidor: &str) -> String {
        let k = self.id_nuevo();
        let s = json!({"key": k, "id": ins["id"], "name": ins["name"], "mc": ins["mc"], "ld": ins["ld"].as_str().unwrap_or("Vanilla"), "acc": cuentas::estado(&self.cfg()).1["id"], "server": servidor, "start": datos::ahora_ms(), "ms": 0});
        self.cambiar_partidas(|l| l.push(s));
        k
    }
    pub fn acaba_partida(&self, clave: &str, ms: u64) {
        self.cambiar_partidas(|l| if let Some(s) = l.iter_mut().rev().find(|s| s["key"] == clave) {
            s["ms"] = json!(ms);
        });
    }
    pub fn estadisticas(&self) -> Value {
        let mut d = self.partidas();
        d["shots"] = json!(self.cuantas_capturas());
        d
    }

    // ---- capturas ----
    fn dir_capturas(&self, id: &str) -> PathBuf {
        self.dir_ins(id).join("screenshots")
    }
    pub fn cuantas_capturas(&self) -> usize {
        self.instancias().iter().map(|i| datos::nombres(&self.dir_capturas(i["id"].as_str().unwrap_or(""))).iter().filter(|f| es_captura(f)).count()).sum()
    }
    fn captura(&self, id: &str, f: &str) -> Result<PathBuf> {
        self.instancia(id)?;
        let p = datos::segura(&self.dir_capturas(id), &datos::nombre_archivo(f)?)?;
        if !(es_captura(f) || f.to_lowercase().ends_with(".mp4")) || !p.is_file() {
            bail!("Captura no encontrada");
        }
        Ok(p)
    }
    /// Las de una instancia, o las de todas con `all`; las más nuevas primero.
    pub fn capturas(&self, id: &str) -> Value {
        let c = self.cfg();
        let mut l = vec![];
        for i in self.instancias().iter().filter(|i| if id == "all" { perfiles::visible(i, &self.perfil, &c) } else { i["id"] == id }) {
            let id = i["id"].as_str().unwrap_or("");
            let d = self.dir_capturas(id);
            let m = datos::leer_json(&d.join("nova-tags.json")).unwrap_or(Value::Null);
            for f in datos::nombres(&d) {
                let clip = f.to_lowercase().ends_with(".mp4");
                if es_captura(&f) || clip {
                    let p = d.join(&f);
                    let t = datos::mtime_ms(&p);
                    l.push((t, json!({"id": id, "inst": i["name"], "file": f, "path": p.to_string_lossy(), "date": t, "clip": clip, "fav": m[&f]["fav"] == true, "tags": m[&f]["tags"].as_array().cloned().unwrap_or_default()})));
                }
            }
        }
        l.sort_by_key(|x| std::cmp::Reverse(x.0));
        l.into_iter().take(600).map(|x| x.1).collect()
    }
    pub fn marcar_captura(&self, id: &str, f: &str, fav: Option<bool>, tags: Option<&Value>) -> Result<()> {
        self.captura(id, f)?;
        let p = self.dir_capturas(id).join("nova-tags.json");
        let mut m = datos::leer_json(&p).filter(Value::is_object).unwrap_or(json!({}));
        if let Some(x) = fav {
            m[f]["fav"] = json!(x);
        }
        if let Some(t) = tags {
            let mut o: Vec<String> = vec![];
            for x in t.as_array().into_iter().flatten().filter_map(Value::as_str) {
                let x: String = x.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(24).collect();
                if !x.is_empty() && !o.contains(&x) && o.len() < 8 {
                    o.push(x);
                }
            }
            m[f]["tags"] = json!(o);
        }
        if m[f]["fav"] != true && m[f]["tags"].as_array().is_none_or(|t| t.is_empty()) {
            m.as_object_mut().expect("es un objeto").remove(f);
        }
        datos::guardar_json(&p, &m)
    }
    /// `copiar`, `abrir`, `carpeta` o `borrar` (a la papelera).
    pub fn con_captura(&self, id: &str, f: &str, que: &str) -> Result<()> {
        let p = self.captura(id, f)?;
        match que {
            "copiar" => self.host.copiar_imagen(&p),
            "abrir" => self.host.abrir_archivo(&p),
            "borrar" => {
                self.host.a_papelera(&p)?;
                let _ = self.marcar_captura(id, f, Some(false), Some(&json!([])));
                Ok(())
            }
            _ => self.host.mostrar_archivo(&p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    #[test]
    fn partidas_y_capturas() {
        let (_d, c) = core();
        let i = c.agregar_instancia(json!({"name": "A", "mc": "1.21.1"}).as_object().unwrap().clone()).unwrap();
        let k = c.empieza_partida(&i, "Hypixel");
        c.acaba_partida(&k, 90_000);
        assert_eq!((&c.partidas()["sessions"][0]["ms"], &c.partidas()["sessions"][0]["server"]), (&json!(90_000), &json!("Hypixel")));
        let id = i["id"].as_str().unwrap();
        let d = c.dir_ins(id).join("screenshots");
        std::fs::create_dir_all(&d).unwrap();
        for f in ["a.png", "b.JPG", "c.txt"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        c.marcar_captura(id, "a.png", Some(true), Some(&json!(["  casa  grande ", "casa grande", ""]))).unwrap();
        let l = c.capturas("all");
        let a = l.as_array().unwrap().iter().find(|x| x["file"] == "a.png").unwrap();
        assert_eq!((l.as_array().unwrap().len(), &a["fav"], &a["tags"]), (2, &json!(true), &json!(["casa grande"])));
        assert!(c.con_captura(id, "../../../instances.json", "abrir").is_err() && c.con_captura(id, "c.txt", "borrar").is_err());
        assert_eq!(c.estadisticas()["shots"], 2);
    }
}
