//! Modpacks de Modrinth (.mrpack) e importación de archivos de instancia.
use crate::bail;
use crate::datos::{self, segura, Huella};
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::{candado, red, version_ok, Core};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

impl Core {
    pub fn versiones_pack(&self, pid: &str) -> Result<Value> {
        let v = self.red.json(&format!("https://api.modrinth.com/v2/project/{}/version", red::cod(pid)))?;
        Ok(json!(v.as_array().into_iter().flatten().map(|v| json!({"id": v["id"], "name": v["name"], "num": v["version_number"], "mc": v["game_versions"], "ld": v["loaders"], "date": v["date_published"], "type": v["version_type"]})).collect::<Vec<_>>()))
    }
    /// Descarga e instala un modpack como instancia nueva.
    pub fn instalar_pack(&self, pid: &str, vid: &str) -> Result<Value> {
        let paso = Mutex::new("buscar la versión del modpack");
        let r = (|| {
            let v = if vid.is_empty() { self.red.json(&format!("https://api.modrinth.com/v2/project/{}/version", red::cod(pid)))?[0].clone() } else { self.red.json(&format!("https://api.modrinth.com/v2/version/{}", red::cod(vid)))? };
            if !v.is_object() {
                bail!("Este modpack no tiene versiones");
            }
            *candado(&paso) = "descargar el modpack";
            self.estado("Descargando modpack…");
            let t = self.temporal()?;
            let n = self.bajar_version(&v, &t.0)?;
            *candado(&paso) = "instalar el modpack";
            self.importar_archivo(&t.0.join(n))
        })();
        self.progreso(0, 0);
        r.map_err(|e| self.con_informe("modpack", e, &candado(&paso), &[("Proyecto", pid), ("Versión", vid)]))
    }

    /// Un `.mrpack` o un `.zip` exportado desde Nova Launcher.
    pub fn importar_archivo(&self, f: &Path) -> Result<Value> {
        self.estado("Importando…");
        let t = self.temporal()?;
        datos::descomprimir(f, &t.0)?;
        // algunos zips llevan todo dentro de una sola carpeta
        let mut base = t.0.clone();
        if let [uno] = datos::nombres(&base).as_slice() {
            if base.join(uno).is_dir() {
                base = base.join(uno);
            }
        }
        if base.join("modrinth.index.json").is_file() {
            return self.instalar_mrpack(&base);
        }
        let m = datos::leer_json(&base.join("nova-instance.json")).filter(|m| m["mc"].as_str().is_some_and(version_ok)).ok_or_else(|| Error::new("Formato no reconocido: usa un .mrpack o un .zip exportado desde Nova Launcher"))?;
        let mut o = m.clone();
        o["custom"] = json!(true);
        let i = self.nueva_instancia(&o)?;
        std::fs::remove_file(base.join("nova-instance.json"))?;
        self.o_deshacer(&i, datos::copiar_carpeta(&base, &self.dir_ins(i["id"].as_str().unwrap_or("x")), &|_| true))?;
        self.estado(format!("Instancia importada: {}", i["name"].as_str().unwrap_or("")));
        Ok(json!({"ins": i, "failed": []}))
    }
    fn o_deshacer<T>(&self, i: &Value, r: Result<T>) -> Result<T> {
        if r.is_err() {
            let _ = self.borrar_instancia(i["id"].as_str().unwrap_or(""));
        }
        r
    }

    fn instalar_mrpack(&self, base: &Path) -> Result<Value> {
        let ix = datos::leer_json(&base.join("modrinth.index.json")).filter(|x| x["dependencies"]["minecraft"].is_string()).ok_or_else(|| Error::new("Modpack no válido"))?;
        let d = &ix["dependencies"];
        if d["quilt-loader"].is_string() {
            bail!("Los modpacks de Quilt no están soportados");
        }
        let (ld, lv) = [("Fabric", "fabric-loader"), ("NeoForge", "neoforge"), ("Forge", "forge")].into_iter().find_map(|(l, k)| d[k].as_str().map(|v| (l, v))).unwrap_or(("Vanilla", ""));
        let nombre = ix["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or("Modpack");
        // se comprueba todo antes de crear nada
        let mut lista = vec![];
        for f in ix["files"].as_array().into_iter().flatten().filter(|f| f["env"]["client"] != "unsupported") {
            let ruta = f["path"].as_str().unwrap_or("");
            segura(Path::new(""), ruta).map_err(|_| Error::new(format!("El modpack intenta escribir fuera de su carpeta: {ruta}")))?;
            let h = Huella::de_json(&f["hashes"]).ok_or_else(|| Error::new(format!("El modpack no trae la huella de {ruta}")))?;
            let u: Vec<String> = f["downloads"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|u| red::descarga_de_modpack(u)).map(String::from).collect();
            lista.push((ruta.to_string(), h, u, f["fileSize"].as_u64().unwrap_or(0)));
        }
        let i = self.nueva_instancia(&json!({"name": nombre, "mc": d["minecraft"], "ld": ld, "loaderVersion": lv, "custom": true}))?;
        let dir = self.dir_ins(i["id"].as_str().unwrap_or("x"));
        let total = lista.len() as u64;
        let (n, fallos) = (AtomicU64::new(0), Mutex::new(Vec::<(String, String)>::new()));
        self.estado(format!("Instalando modpack: {nombre}"));
        let r = self.repartir(&lista, 8, |x| x.3, |(ruta, h, urls, _)| {
            let mut e = Error::new("dirección de descarga no permitida");
            let mut ok = false;
            for u in urls {
                match self.bajar(u, &segura(&dir, ruta)?, Opc { huella: Some(h.clone()), en_grupo: true, avance: None }) {
                    Ok(_) => { ok = true; break; }
                    Err(x) if x.cancelado => return Err(x),
                    Err(x) => e = x,
                }
            }
            if !ok {
                candado(&fallos).push((ruta.clone(), e.msg));
            }
            self.progreso(n.fetch_add(1, Relaxed) + 1, total);
            Ok(())
        }).and_then(|()| {
            for o in ["overrides", "client-overrides"] {
                if base.join(o).is_dir() {
                    datos::copiar_carpeta(&base.join(o), &dir, &|_| true)?;
                }
            }
            Ok(())
        });
        self.progreso(0, 0);
        self.o_deshacer(&i, r)?;
        let fallos = std::mem::take(&mut *candado(&fallos));
        let faltan = if fallos.is_empty() { String::new() } else { format!(" (faltan {} archivos)", fallos.len()) };
        if !fallos.is_empty() {
            let l = fallos.iter().take(60).map(|(r, e)| format!("{r} → {e}")).collect::<Vec<_>>().join("\n  ");
            self.informe("modpack-archivos", &Error::new(format!("{} archivos no se pudieron descargar", fallos.len())), "descargar los mods", &[("Modpack", nombre), ("Archivos que fallaron", &l)]);
        }
        self.estado(format!("Modpack instalado: {nombre}{faltan}"));
        self.notificar("Modpack instalado", &format!("{nombre}{faltan}"));
        Ok(json!({"ins": i, "failed": fallos.iter().map(|f| f.0.rsplit('/').next().unwrap_or("")).collect::<Vec<_>>()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    use std::io::Write;
    fn pack(d: &Path, ix: Value) -> std::path::PathBuf {
        let f = d.join("p.mrpack");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("modrinth.index.json", o).unwrap();
        z.write_all(ix.to_string().as_bytes()).unwrap();
        z.start_file("overrides/config/a.txt", o).unwrap();
        z.write_all(b"1").unwrap();
        z.finish().unwrap();
        f
    }
    #[test]
    fn mrpack() {
        let (d, c) = core();
        let r = c.importar_archivo(&pack(d.path(), json!({"name": "Pack", "dependencies": {"minecraft": "1.21.1", "neoforge": "21.1.77"}, "files": []}))).unwrap();
        assert_eq!((&r["ins"]["ld"], &r["ins"]["loaderVersion"]), (&json!("NeoForge"), &json!("21.1.77")));
        assert!(c.dir_ins(r["ins"]["id"].as_str().unwrap()).join("config/a.txt").exists());
        assert_eq!(datos::nombres(&c.root.join("cache/tmp")).len(), 0, "no deja temporales");
        let malo = json!({"dependencies": {"minecraft": "1.21.1"}, "files": [{"path": "../../x.jar", "hashes": {"sha1": "a".repeat(40)}, "downloads": []}]});
        assert!(c.importar_archivo(&pack(d.path(), malo)).unwrap_err().msg.contains("fuera"));
        assert!(c.importar_archivo(&pack(d.path(), json!({"dependencies": {"minecraft": "1.21", "quilt-loader": "1"}}))).is_err());
        let externo = json!({"dependencies": {"minecraft": "1.21.1"}, "files": [{"path": "mods/x.jar", "hashes": {"sha1": "a".repeat(40)}, "downloads": ["https://malo.example/x.jar"]}]});
        let r = c.importar_archivo(&pack(d.path(), externo)).unwrap();
        assert_eq!(r["failed"], json!(["x.jar"]));
        assert_eq!(c.instancias().len(), 2, "las fallidas no dejan instancias a medias");
    }
}
