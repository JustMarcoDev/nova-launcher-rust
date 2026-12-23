//! Limpieza de lo que ya no usa ninguna instancia. Todo lo que borra se puede volver a descargar, salvo registros viejos.
use crate::bail;
use crate::datos;
use crate::error::Result;
use crate::versiones::maven;
use crate::Core;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

const DIA: u64 = 86_400_000;

struct Resto {
    p: PathBuf,
    nombre: String,
    tam: u64,
}
struct Grupo {
    id: &'static str,
    t: &'static str,
    d: &'static str,
    l: Vec<Resto>,
}
fn carpeta_de(r: &str) -> String {
    r.rsplit_once('/').map(|x| x.0).unwrap_or("").into()
}

impl Core {
    fn versiones_en_uso(&self) -> (Vec<String>, HashSet<String>) {
        let hay = datos::carpetas(&self.dir_versiones());
        let mut uso = HashSet::new();
        for i in self.instancias() {
            let (mc, ld) = (i["mc"].as_str().unwrap_or(""), i["ld"].as_str().unwrap_or("Vanilla"));
            uso.insert(mc.to_string());
            for d in &hay {
                // la ficha dice de qué Minecraft hereda: vale para cualquier cargador
                let de = datos::leer_json(&self.ficha_de(d)).and_then(|f| f["inheritsFrom"].as_str().map(String::from));
                let pinta = match ld { "Fabric" => d.starts_with("fabric-loader-"), "Forge" => d.contains("-forge-"), "NeoForge" => d.starts_with("neoforge-"), _ => false };
                if pinta && de.as_deref() == Some(mc) {
                    uso.insert(d.clone());
                }
            }
        }
        let t = datos::ahora_ms();
        uso.extend(hay.iter().filter(|d| t.saturating_sub(datos::mtime_ms(&self.dir_versiones().join(d))) < 2 * DIA).cloned());
        (hay, uso)
    }
    fn librerias_en_uso(&self, v: &HashSet<String>) -> HashSet<String> {
        let mut o = HashSet::new();
        for v in v {
            let f = datos::leer_json(&self.ficha_de(v)).unwrap_or(Value::Null);
            for l in f["libraries"].as_array().into_iter().flatten() {
                if let Some((r, _)) = l["name"].as_str().and_then(|n| maven(n).ok()) {
                    o.insert(carpeta_de(&r));
                }
                let d = &l["downloads"];
                for a in d["classifiers"].as_object().into_iter().flatten().map(|x| x.1).chain([&d["artifact"]]) {
                    if let Some(p) = a["path"].as_str() {
                        o.insert(carpeta_de(p));
                    }
                }
            }
        }
        o
    }

    fn restos(&self) -> Vec<Grupo> {
        let t = datos::ahora_ms();
        let viejo = |f: u64, dias: u64| t.saturating_sub(f) > dias * DIA;
        let r = |p: PathBuf, nombre: String| Resto { tam: datos::tamano(&p), p, nombre };
        let (hay, uso) = self.versiones_en_uso();
        let vers = hay.iter().filter(|d| !uso.contains(*d)).map(|d| r(self.dir_versiones().join(d), d.clone())).collect();

        let en_uso = self.librerias_en_uso(&uso);
        let forge = uso.iter().any(|d| d.contains("forge"));
        let ld = self.root.join("libraries");
        let mut libs: BTreeMap<String, u64> = BTreeMap::new();
        for (rel, _, tam, f) in datos::recorrer(&ld) {
            let d = carpeta_de(&rel);
            // los instaladores de Forge dejan archivos que su ficha no siempre nombra
            let suyo = forge && ["net/minecraftforge/", "net/neoforged/", "net/minecraft/", "de/oceanlabs/", "cpw/"].iter().any(|x| rel.starts_with(x));
            if !en_uso.contains(&d) && !suyo && viejo(f, 2) {
                *libs.entry(d).or_default() += tam;
            }
        }
        let libs = libs.into_iter().map(|(d, tam)| Resto { p: ld.join(&d), nombre: d, tam }).collect();

        let mut logs = datos::recorrer(&self.dir_logs());
        logs.sort_by_key(|x| std::cmp::Reverse(x.3));
        let mut regs: Vec<Resto> = logs.into_iter().skip(5).filter(|x| viejo(x.3, 14)).map(|x| Resto { nombre: x.0, p: x.1, tam: x.2 }).collect();
        for i in self.instancias() {
            for s in ["crash-reports", "logs"] {
                let d = self.dir_ins(i["id"].as_str().unwrap_or("x")).join(s);
                regs.extend(datos::recorrer(&d).into_iter().filter(|x| x.0 != "latest.log" && viejo(x.3, 30)).map(|x| Resto { nombre: format!("{} · {}", i["name"].as_str().unwrap_or(""), x.0), p: x.1, tam: x.2 }));
            }
        }

        let mut tmp: Vec<Resto> = vec![];
        let mut zonas = vec![self.root.join("java"), self.root.join("cache"), self.dir_versiones(), ld.clone(), self.root.join("assets")];
        for i in self.instancias() {
            zonas.extend(["mods", "shaderpacks", "resourcepacks"].map(|s| self.dir_ins(i["id"].as_str().unwrap_or("x")).join(s)));
        }
        for z in zonas {
            tmp.extend(datos::recorrer(&z).into_iter().filter(|x| (x.0.ends_with(".part") || x.0.ends_with(".part.meta") || x.0.ends_with(".tmp")) && viejo(x.3, 2)).map(|x| Resto { nombre: x.0, p: x.1, tam: x.2 }));
        }
        let img = r(self.root.join("cache").join("img"), "Caché de imágenes".into());
        vec![
            Grupo { id: "versions", t: "Versiones de Minecraft sin uso", d: "Versiones y cargadores que ninguna instancia usa. Se descargan otra vez si los necesitas.", l: vers },
            Grupo { id: "libs", t: "Librerías sin uso", d: "Archivos de versiones antiguas de librerías que ya no necesita ninguna versión instalada.", l: libs },
            Grupo { id: "logs", t: "Registros e informes de fallos viejos", d: "Registros del launcher de más de 14 días (se conservan los 5 últimos) e informes de fallos de más de 30 días.", l: regs },
            Grupo { id: "imgs", t: "Caché de imágenes", d: "Imágenes de mods y modpacks guardadas para verse al instante. Se vuelven a descargar al abrir el buscador.", l: if img.tam > 0 { vec![img] } else { vec![] } },
            Grupo { id: "temp", t: "Archivos temporales", d: "Restos de instalaciones, de la preparación en segundo plano y descargas a medias de más de 2 días.", l: tmp },
        ]
    }

    pub fn mirar_limpieza(&self) -> Value {
        let c: Vec<Value> = self.restos().iter().map(|g| json!({"id": g.id, "title": g.t, "desc": g.d, "count": g.l.len(), "size": g.l.iter().map(|x| x.tam).sum::<u64>(), "sample": g.l.iter().take(4).map(|x| &x.nombre).collect::<Vec<_>>()})).collect();
        json!({"running": self.alguna_abierta(), "cats": c})
    }
    pub fn limpiar_restos(&self, ids: &Value) -> Result<Value> {
        if self.alguna_abierta() {
            bail!("Cierra Minecraft antes de limpiar");
        }
        let Ok(_g) = self.preparando.try_lock() else { bail!("Espera a que termine la descarga en marcha") };
        let (mut libre, mut n) = (0, 0);
        for g in self.restos().into_iter().filter(|g| ids.as_array().is_some_and(|a| a.iter().any(|x| x == g.id))) {
            for x in g.l {
                if x.p.starts_with(&self.root) && x.p != self.root && datos::borrar(&x.p).is_ok() {
                    libre += x.tam;
                    n += 1;
                }
            }
        }
        self.olvidar_preparadas();
        Ok(json!({"freed": libre, "count": n}))
    }
}

#[cfg(test)]
mod tests {
    use crate::{datos, pruebas::core};
    use serde_json::json;
    use std::time::{Duration, SystemTime};

    #[test]
    fn solo_lo_que_sobra() {
        let (_d, c) = core();
        let i = c.nueva_instancia(&json!({"mc": "1.21.1", "ld": "Fabric"})).unwrap();
        let ficha = |id: &str, de: Option<&str>, lib: &str| datos::guardar_json(&c.ficha_de(id), &json!({"inheritsFrom": de, "libraries": [{"name": lib}]})).unwrap();
        ficha("1.21.1", None, "a:usada:1");
        ficha("fabric-loader-0.16-1.21.1", Some("1.21.1"), "f:loader:1");
        ficha("1.8.9", None, "a:vieja:1");
        for l in ["a/usada/1/x.jar", "f/loader/1/x.jar", "a/vieja/1/x.jar"] {
            let p = c.root.join("libraries").join(l);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "123").unwrap();
        }
        let mundo = c.dir_ins(i["id"].as_str().unwrap()).join("saves/m/level.dat");
        std::fs::create_dir_all(mundo.parent().unwrap()).unwrap();
        std::fs::write(&mundo, "x").unwrap();
        // todo envejece 90 días: así se comprueba que se conserva por estar en uso, no por ser reciente
        let t = SystemTime::now() - Duration::from_secs(90 * 86400);
        for (_, p, ..) in datos::recorrer(&c.root) {
            std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
        }
        for d in datos::carpetas(&c.dir_versiones()) {
            use std::os::windows::fs::OpenOptionsExt;
            // 0x02000000 = FILE_FLAG_BACKUP_SEMANTICS, necesario para abrir una carpeta
            std::fs::File::options().write(true).custom_flags(0x0200_0000).open(c.dir_versiones().join(d)).unwrap().set_modified(t).unwrap();
        }
        let r = c.limpiar_restos(&json!(["versions", "libs", "logs", "imgs", "temp"])).unwrap();
        assert_eq!(r["count"], 2, "{r}");
        assert!(!c.dir_versiones().join("1.8.9").exists() && c.dir_versiones().join("fabric-loader-0.16-1.21.1").exists());
        assert!(!c.root.join("libraries/a/vieja/1").exists() && c.root.join("libraries/a/usada/1/x.jar").exists() && c.root.join("libraries/f/loader/1").exists());
        assert!(mundo.exists() && c.pdir.exists());
    }
}
