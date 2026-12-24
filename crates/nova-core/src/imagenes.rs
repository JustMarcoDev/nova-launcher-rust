//! Iconos y capturas del catálogo, guardados en el PC para que carguen al instante y se vean sin conexión.
use crate::{datos, Core};
use std::io::Read;

const SERVIDORES: [&str; 7] = ["launchercontent.mojang.com", "minotar.net", "cdn.modrinth.com", "cdn-raw.modrinth.com", "media.forgecdn.net", "edge.forgecdn.net", "raw.githubusercontent.com"];
const MAX: u64 = 5_000_000;

impl Core {
    /// Imagen que ya está en este PC (capturas, iconos de mundos y skins) o que venía dentro de otra respuesta (iconos de servidores).
    pub fn imagen_local(&self, u: &str) -> Option<Vec<u8>> {
        if let Some(d) = u.strip_prefix("data:image/png;base64,") {
            use base64::Engine;
            return base64::engine::general_purpose::STANDARD.decode(d.trim()).ok();
        }
        let p = std::path::Path::new(u.strip_prefix("file:")?);
        // solo lo de la carpeta del launcher
        if !p.canonicalize().ok()?.starts_with(self.root.canonicalize().ok()?) {
            return None;
        }
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) {
            let i = crate::medios::Video::abrir(p).ok()?.hasta(0.5).ok()??;
            let mut o = std::io::Cursor::new(vec![]);
            i.write_to(&mut o, image::ImageFormat::Bmp).ok()?;
            return Some(o.into_inner());
        }
        let n = std::fs::metadata(p).ok()?.len();
        (n <= 40 << 20).then(|| std::fs::read(p).ok()).flatten()
    }

    /// Devuelve (tipo, contenido), o el código HTTP del fallo.
    pub fn imagen(&self, u: &str) -> Result<(String, Vec<u8>), u16> {
        let x = url::Url::parse(u).map_err(|_| 400u16)?;
        if x.scheme() != "https" || x.port().is_some() || !x.host_str().is_some_and(|h| SERVIDORES.contains(&h)) {
            return Err(403);
        }
        let d = self.root.join("cache").join("img");
        let f = d.join(datos::sha1_hex(x.as_str().as_bytes()));
        let ft = datos::con_sufijo(&f, ".t");
        if let (Ok(b), Ok(t)) = (std::fs::read(&f), std::fs::read_to_string(&ft)) {
            // la fecha marca el último uso: la limpieza borra primero lo que hace más que no se ve
            let _ = std::fs::File::options().write(true).open(&f).and_then(|h| h.set_modified(std::time::SystemTime::now()));
            return Ok((t, b));
        }
        let r = self.red.http.get(x).send().map_err(|_| 504u16)?;
        let t = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        if !r.status().is_success() || !t.starts_with("image/") {
            return Err(502);
        }
        let mut b = vec![];
        r.take(MAX + 1).read_to_end(&mut b).map_err(|_| 504u16)?;
        if b.len() as u64 > MAX {
            return Err(502);
        }
        if std::fs::create_dir_all(&d).is_ok() && std::fs::write(&f, &b).is_ok() {
            let _ = std::fs::write(ft, &t);
        }
        Ok((t, b))
    }

    /// Al abrir: fuera lo que lleva 30 días sin usarse y, si una caché pasa de 100 MB, lo más antiguo hasta 80.
    pub fn podar_cache(&self) {
        for c in ["img", "net"] {
            let mut l = datos::recorrer(&self.root.join("cache").join(c));
            l.sort_by_key(|x| x.3);
            let mut tot: u64 = l.iter().map(|x| x.2).sum();
            let limite = datos::ahora_ms().saturating_sub(30 * 86_400_000);
            let tope = if tot > 100_000_000 { 80_000_000 } else { u64::MAX };
            for (_, p, tam, t) in l {
                if t < limite || tot > tope {
                    let _ = std::fs::remove_file(p);
                    tot -= tam;
                }
            }
        }
        // restos de un cierre a mitad de una instalación
        let _ = datos::borrar(&self.root.join("cache").join("tmp"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn solo_servidores_conocidos() {
        let (_d, c) = crate::pruebas::core();
        assert_eq!(c.imagen("https://malo.net/a.png"), Err(403));
        assert_eq!(c.imagen("http://cdn.modrinth.com/a.png"), Err(403));
        assert_eq!(c.imagen("nada"), Err(400));
    }
}
