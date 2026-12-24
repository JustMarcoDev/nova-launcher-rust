//! Skins: biblioteca, skin de cada cuenta, cambio en Mojang y skin en vivo para el mod.
use crate::error::{Error, Result};
use crate::{bail, cuentas, datos, Core};
use reqwest::blocking::{multipart, RequestBuilder};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MOJANG: &str = "https://api.minecraftservices.com/minecraft/profile";

/// Tamaño de un PNG de skin válido: 64×64, o 64×32 las antiguas.
fn comprobar(b: &[u8]) -> Result<()> {
    if b.len() < 68 || b.len() > 200_000 || &b[1..4] != b"PNG" {
        bail!("Ese archivo no es una imagen PNG válida");
    }
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if n(16) != 64 || (n(20) != 64 && n(20) != 32) {
        bail!("Una skin de Minecraft mide 64×64 píxeles (o 64×32 las antiguas)");
    }
    Ok(())
}
fn id_ok(s: &str) -> bool {
    s.len() >= 4 && s.len() <= 21 && s.starts_with('s') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
fn nombre(n: &str) -> String {
    n.chars().filter(|c| c.is_alphanumeric() || " _.-".contains(*c)).collect::<String>().trim().chars().take(30).collect()
}
fn modelo(m: &Value) -> &'static str {
    if m == "slim" { "slim" } else { "classic" }
}

impl Core {
    fn dir_skins(&self) -> PathBuf {
        let d = self.dir_nova().join("skins");
        let _ = std::fs::create_dir_all(&d);
        d
    }
    fn f_skin(&self, id: &str) -> PathBuf {
        self.dir_skins().join(format!("{id}.png"))
    }
    fn lista_skins(&self) -> Vec<Value> {
        datos::leer_json(&self.dir_skins().join("skins.json")).and_then(|v| v.as_array().cloned()).unwrap_or_default().into_iter()
            .filter(|x| x["id"].as_str().is_some_and(|i| id_ok(i) && self.f_skin(i).is_file())).collect()
    }
    fn guardar_skins(&self, l: Vec<Value>) -> Result<()> {
        datos::guardar_json(&self.dir_skins().join("skins.json"), &json!(l))
    }
    fn skin(&self, id: &str) -> Result<Value> {
        self.lista_skins().into_iter().find(|x| x["id"] == id).ok_or_else(|| Error::new("Skin no encontrada"))
    }
    /// Skin guardada de un jugador con cuenta de Microsoft (la descarga `skin_de_nombre`).
    pub fn skin_guardada(&self, n: &str) -> PathBuf {
        let n: String = n.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || "_-".contains(c) { c } else { '_' }).take(40).collect();
        self.dir_nova().join(format!("skin-{n}.png"))
    }
    fn skin_de_nombre(&self, n: &str) -> Option<PathBuf> {
        let f = self.skin_guardada(n);
        if let Ok(b) = self.red.http.get(format!("https://minotar.net/skin/{}.png", crate::red::cod(n))).timeout(Duration::from_secs(4)).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()) {
            if comprobar(&b).is_ok() {
                let _ = std::fs::write(&f, b);
            }
        }
        f.is_file().then_some(f)
    }
    /// La que se eligió para una cuenta, si sigue en la biblioteca.
    pub fn skin_elegida(&self, cuenta: &str) -> Option<PathBuf> {
        let c = self.cfg();
        let id = c["skinSel"][cuenta].as_str()?;
        self.skin(id).ok().map(|_| self.f_skin(id))
    }
    fn elegir_skin(&self, cuenta: &str, id: Option<&str>) -> Result<()> {
        self.cambiar_cfg(|c| {
            if !c["skinSel"].is_object() {
                c["skinSel"] = json!({});
            }
            match id {
                Some(i) => c["skinSel"][cuenta] = json!(i),
                None => drop(c["skinSel"].as_object_mut().and_then(|m| m.remove(cuenta))),
            }
            Ok(())
        })?;
        self.escribir_cuentas();
        self.skin_en_vivo();
        Ok(())
    }
    fn cuenta_activa(&self) -> Value {
        cuentas::estado(&self.cfg()).1
    }
    /// Deja la skin en `skin-local.png/json`: el mod lo mira cada segundo y cambia al jugador sin reiniciar.
    pub fn skin_en_vivo(&self) {
        let (a, d) = (self.cuenta_activa(), self.dir_nova());
        let id = self.cfg()["skinSel"][a["id"].as_str().unwrap_or("")].as_str().unwrap_or("").to_string();
        let x = self.skin(&id).ok();
        let on = x.is_some() && {
            let t = d.join("skin-local.png.tmp");
            std::fs::copy(self.f_skin(&id), &t).is_ok() && datos::mover(&t, &d.join("skin-local.png")).is_ok()
        };
        // sin conexión y sin skin elegida: el mod pone a Steve; si no, el juego reparte una al azar según el nombre
        let steve = !on && a["type"] != "microsoft";
        let _ = datos::guardar_json(&d.join("skin-local.json"), &json!({"on": on || steve, "steve": steve, "user": a["name"], "model": x.as_ref().map_or("classic", |x| modelo(&x["model"])), "v": datos::ahora_ms(), "id": if on { id.as_str() } else { "" }}));
    }
    /// Si la skin se cambió dentro del juego, el launcher se queda con esa elección.
    fn skin_del_juego(&self) {
        let (a, f) = (self.cuenta_activa(), self.dir_nova().join("skin-local.json"));
        let Some(mut o) = datos::leer_json(&f).filter(|o| o["by"] == "mod" && o["user"] == a["name"]) else { return };
        let id = o["id"].as_str().filter(|i| o["on"] == true && self.skin(i).is_ok()).map(String::from);
        o.as_object_mut().expect("es un objeto").remove("by");
        let _ = datos::guardar_json(&f, &o);
        let _ = self.elegir_skin(a["id"].as_str().unwrap_or(""), id.as_deref());
    }
    /// Skin que se pasa al juego al abrirlo.
    pub fn skin_para(&self, act: &Value) -> Option<PathBuf> {
        self.skin_del_juego();
        self.skin_en_vivo();
        self.skin_elegida(act["id"].as_str().unwrap_or("")).or_else(|| (act["type"] == "microsoft").then(|| self.skin_de_nombre(act["name"].as_str().unwrap_or(""))).flatten())
    }

    pub fn ver_skins(&self) -> Value {
        self.skin_del_juego();
        let a = self.cuenta_activa();
        let sel = self.cfg()["skinSel"][a["id"].as_str().unwrap_or("")].clone();
        let l: Vec<Value> = self.lista_skins().iter().map(|x| json!({"id": x["id"], "name": x["name"], "model": modelo(&x["model"]), "file": self.f_skin(x["id"].as_str().unwrap_or("")).to_string_lossy()})).collect();
        json!({"sel": if l.iter().any(|x| x["id"] == sel) { sel } else { json!("") }, "skins": l, "acc": {"type": a["type"], "name": a["name"]}})
    }
    pub fn guardar_skin(&self, f: &Path, n: &str, m: &Value) -> Result<Value> {
        let b = std::fs::read(f)?;
        comprobar(&b)?;
        let mut l = self.lista_skins();
        if l.len() >= 60 {
            bail!("Has guardado demasiadas skins: borra alguna");
        }
        let id = format!("s{}", self.id_nuevo());
        std::fs::write(self.f_skin(&id), b)?;
        let n = Some(nombre(n)).filter(|n| !n.is_empty()).unwrap_or("Skin".into());
        l.push(json!({"id": id, "name": n, "model": modelo(m)}));
        self.guardar_skins(l)?;
        Ok(json!({"id": id}))
    }
    /// Cambia el nombre, el modelo o el archivo de una skin guardada.
    pub fn editar_skin(&self, id: &str, n: Option<&str>, m: Option<&Value>, f: Option<&Path>) -> Result<()> {
        self.skin(id)?;
        let n = n.map(nombre);
        if n.as_deref() == Some("") {
            bail!("Escribe un nombre para la skin");
        }
        if let Some(f) = f {
            let b = std::fs::read(f)?;
            comprobar(&b)?;
            std::fs::write(self.f_skin(id), b)?;
        }
        let mut l = self.lista_skins();
        for x in l.iter_mut().filter(|x| x["id"] == id) {
            if let Some(n) = &n {
                x["name"] = json!(n);
            }
            if let Some(m) = m {
                x["model"] = json!(modelo(m));
            }
        }
        self.guardar_skins(l)?;
        if self.cfg()["skinSel"][self.cuenta_activa()["id"].as_str().unwrap_or("")] == id {
            self.skin_en_vivo();
        }
        Ok(())
    }
    pub fn borrar_skin(&self, id: &str) -> Result<()> {
        self.skin(id)?;
        let mut l = self.lista_skins();
        l.retain(|x| x["id"] != id);
        self.guardar_skins(l)?;
        std::fs::remove_file(self.f_skin(id))?;
        self.cambiar_cfg(|c| {
            if let Some(m) = c["skinSel"].as_object_mut() {
                m.retain(|_, v| v != id);
            }
            Ok(())
        })?;
        self.skin_en_vivo();
        Ok(())
    }
    pub fn abrir_skins(&self) -> Result<()> {
        self.host.abrir_carpeta(&self.dir_skins())
    }

    // ---- Mojang ----
    fn mojang(&self, r: RequestBuilder) -> Result<Value> {
        let a = self.cuenta_activa();
        if a["type"] != "microsoft" {
            bail!("Esta función es para cuentas de Microsoft");
        }
        let s = self.renovar_sesion(&a).map_err(|e| if matches!(e.http, Some(400 | 401)) { Error::new(format!("La sesión de Microsoft de «{}» caducó. Vuelve a iniciarla desde la cuenta (barra superior).", a["name"].as_str().unwrap_or(""))) } else { e })?;
        let r = r.bearer_auth(&s.token).timeout(Duration::from_secs(20)).send()?;
        match r.status().as_u16() {
            200..=299 => Ok(r.json().unwrap_or(Value::Null)),
            401 => bail!("La sesión de Microsoft caducó. Vuelve a iniciarla desde la cuenta (barra superior)."),
            429 => bail!("Mojang limita los cambios de skin. Espera un minuto y vuelve a intentarlo."),
            n => {
                let m: String = r.json::<Value>().ok().and_then(|v| v["errorMessage"].as_str().map(|x| x.chars().take(120).collect())).unwrap_or_default();
                bail!("Mojang rechazó el cambio ({n}){}{m}", if m.is_empty() { "" } else { ": " })
            }
        }
    }
    /// Con cuenta de Microsoft se sube a Mojang (la ve todo el mundo); sin conexión solo la ves tú.
    pub fn usar_skin(&self, id: &str) -> Result<Value> {
        let (x, a) = (self.skin(id)?, self.cuenta_activa());
        let ms = a["type"] == "microsoft";
        if ms {
            let p = multipart::Part::bytes(std::fs::read(self.f_skin(id))?).file_name("skin.png").mime_str("image/png")?;
            self.mojang(self.red.http.post(format!("{MOJANG}/skins")).multipart(multipart::Form::new().text("variant", modelo(&x["model"])).part("file", p)))?;
        }
        self.elegir_skin(a["id"].as_str().unwrap_or(""), Some(id))?;
        Ok(json!({"mode": if ms { "microsoft" } else { "offline" }}))
    }
    pub fn quitar_skin(&self) -> Result<()> {
        self.elegir_skin(self.cuenta_activa()["id"].as_str().unwrap_or(""), None)
    }
    fn textura(&self, u: &Value, clave: &str) -> String {
        let bajar = || -> Option<String> {
            let u = u.as_str()?.replacen("http://", "https://", 1);
            let h = url::Url::parse(&u).ok()?;
            h.host_str().filter(|h| *h == "minecraft.net" || h.ends_with(".minecraft.net")).filter(|_| h.scheme() == "https")?;
            let b = self.red.http.get(u).timeout(Duration::from_secs(10)).send().ok()?.bytes().ok()?;
            (b.len() < 200_000 && b.get(1..4)? == b"PNG").then_some(())?;
            let f = self.root.join("cache").join(format!("{clave}.png"));
            std::fs::create_dir_all(f.parent()?).ok()?;
            std::fs::write(&f, b).ok()?;
            Some(f.to_string_lossy().into_owned())
        };
        bajar().unwrap_or_default()
    }
    /// Skin y capas que tiene ahora mismo la cuenta de Microsoft.
    pub fn skin_actual(&self) -> Result<Value> {
        if self.cuenta_activa()["type"] != "microsoft" {
            return Ok(json!({"offline": true}));
        }
        let p = self.mojang(self.red.http.get(MOJANG))?;
        let l = p["skins"].as_array().cloned().unwrap_or_default();
        let s = l.iter().find(|x| x["state"] == "ACTIVE").or(l.first()).map(|x| json!({"variant": if x["variant"].as_str().is_some_and(|v| v.eq_ignore_ascii_case("slim")) { "slim" } else { "classic" }, "file": self.textura(&x["url"], "skin-actual")}));
        let k: Vec<Value> = p["capes"].as_array().into_iter().flatten().enumerate().map(|(i, c)| json!({"id": c["id"], "alias": c["alias"].as_str().unwrap_or("Capa"), "active": c["state"] == "ACTIVE", "file": self.textura(&c["url"], &format!("capa-{i}"))})).collect();
        Ok(json!({"name": p["name"], "skin": s, "capes": k}))
    }
    pub fn poner_capa(&self, id: &str) -> Result<()> {
        let u = format!("{MOJANG}/capes/active");
        self.mojang(if id.is_empty() { self.red.http.delete(u) } else { self.red.http.put(u).json(&json!({"capeId": id})) }).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    #[test]
    fn biblioteca_y_skin_en_vivo() {
        let (d, c) = core();
        let f = d.path().join("a.png");
        image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([x as u8, y as u8, (x * y) as u8, 255])).save(&f).unwrap();
        let mala = d.path().join("b.png");
        image::RgbaImage::new(32, 32).save(&mala).unwrap();
        assert!(c.guardar_skin(&mala, "x", &Value::Null).is_err());
        let id = c.guardar_skin(&f, "  <Mi> skin ñ ", &json!("slim")).unwrap()["id"].as_str().unwrap().to_string();
        assert_eq!(c.usar_skin(&id).unwrap()["mode"], "offline");
        let v = c.ver_skins();
        assert_eq!((&v["sel"], &v["skins"][0]["name"], &v["skins"][0]["model"]), (&json!(id), &json!("Mi skin ñ"), &json!("slim")));
        let j = || datos::leer_json(&c.dir_nova().join("skin-local.json")).unwrap();
        assert_eq!((&j()["on"], &j()["steve"], &j()["model"]), (&json!(true), &json!(false), &json!("slim")));
        // el juego la quita
        let mut o = j();
        o["by"] = json!("mod");
        o["on"] = json!(false);
        datos::guardar_json(&c.dir_nova().join("skin-local.json"), &o).unwrap();
        assert_eq!(c.ver_skins()["sel"], "");
        assert!(c.editar_skin(&id, Some("<>"), None, None).is_err());
        c.borrar_skin(&id).unwrap();
        assert!(c.ver_skins()["skins"].as_array().unwrap().is_empty() && j()["steve"] == true);
        assert!(c.usar_skin("../x").is_err());
    }
}
