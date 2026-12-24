//! Peticiones HTTPS con reintento y copia en disco para cuando no hay conexión.
use crate::bail;
use crate::datos::{sha1_hex, Huella};
use crate::error::{Error, Result};
use reqwest::blocking::{Client, Response};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const MANIFIESTO: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const UA: &str = concat!("NovaLauncherRust/", env!("CARGO_PKG_VERSION"), " (github.com/JustMarcoDev)");
const MAX_COPIA: usize = 30 << 20;

pub struct Red {
    pub http: Client,
    copia: PathBuf,
    en_linea: Mutex<Option<(Instant, bool)>>,
}

impl Red {
    pub fn nueva(root: PathBuf) -> Result<Red> {
        let http = Client::builder().user_agent(UA).connect_timeout(Duration::from_secs(12)).timeout(Duration::from_secs(30)).build()?;
        Ok(Red { http, copia: root.join("cache").join("net"), en_linea: Mutex::new(None) })
    }

    /// Bytes de un servidor alternativo, solo si la huella coincide.
    fn del_espejo(&self, u: &str, h: Option<&Huella>) -> Option<Vec<u8>> {
        let Some(Huella::Sha1(w)) = h else { return None };
        self.pedir(&espejo(u)?).ok().filter(|b| sha1_hex(b) == w.to_lowercase())
    }
    fn pedir(&self, u: &str) -> Result<Vec<u8>> {
        let r = self.http.get(u).send()?;
        if !r.status().is_success() {
            return Err(Error::http(r.status().as_u16()));
        }
        Ok(r.bytes()?.to_vec())
    }

    /// Descarga pequeña. Si falla la red se usa la última copia buena (y si hay huella, se vuelve a comprobar).
    pub fn bytes(&self, u: &str, h: Option<&Huella>) -> Result<Vec<u8>> {
        let f = self.copia.join(format!("{}.bin", sha1_hex(u.as_bytes())));
        let vale = |b: &[u8]| match h {
            Some(Huella::Sha1(w)) => sha1_hex(b) == w.to_lowercase(),
            _ => true,
        };
        let mut err = Error::new("Sin conexión");
        for intento in 0..2 {
            match self.pedir(u) {
                Ok(b) if vale(&b) => {
                    if b.len() <= MAX_COPIA && std::fs::create_dir_all(&self.copia).is_ok() {
                        let t = crate::datos::con_sufijo(&f, &format!(".{:?}.tmp", std::thread::current().id()).replace(['(', ')'], ""));
                        if std::fs::write(&t, &b).is_ok() && std::fs::rename(&t, &f).is_err() {
                            let _ = std::fs::remove_file(&t);
                        }
                    }
                    return Ok(b);
                }
                Ok(_) => err = Error::new("El archivo recibido no coincide con su huella"),
                // el servidor respondió que no: insistir o usar una copia vieja escondería el motivo
                Err(e) if e.http.is_some_and(|c| (400..500).contains(&c) && c != 408 && c != 429) => return Err(e),
                Err(e) => err = e,
            }
            if intento == 0 {
                std::thread::sleep(Duration::from_millis(600));
            }
        }
        match std::fs::read(&f) {
            Ok(b) if vale(&b) => Ok(b),
            _ => self.del_espejo(u, h).ok_or(err),
        }
    }
    pub fn json(&self, u: &str) -> Result<Value> {
        Ok(serde_json::from_slice(&self.bytes(u, None)?)?)
    }
    pub fn texto(&self, u: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes(u, None)?).into_owned())
    }
    pub fn post(&self, u: &str, cuerpo: &Value) -> Result<Value> {
        leer(self.http.post(u).json(cuerpo).send()?)
    }

    pub fn en_linea(&self, forzar: bool) -> bool {
        if let Some((t, v)) = *crate::candado(&self.en_linea) {
            if !forzar && t.elapsed() < Duration::from_secs(15) {
                return v;
            }
        }
        let v = self.http.head(MANIFIESTO).timeout(Duration::from_secs(5)).send().is_ok_and(|r| r.status().is_success());
        *crate::candado(&self.en_linea) = Some((Instant::now(), v));
        v
    }
}

pub fn leer(r: Response) -> Result<Value> {
    if !r.status().is_success() {
        return Err(Error::http(r.status().as_u16()));
    }
    Ok(r.json()?)
}

/// La interfaz solo puede consultar estos servidores: si algún día se colara código en ella, no podría usar el launcher para llegar a otro sitio.
const PERMITIDOS: [&str; 5] = ["meta.fabricmc.net", "files.minecraftforge.net", "maven.neoforged.net", "api.modrinth.com", "launchercontent.mojang.com"];
pub fn permitida(u: &str) -> Result<()> {
    let x = url::Url::parse(u).map_err(|_| Error::new("Dirección no válida"))?;
    if x.scheme() != "https" || x.port().is_some() || !x.username().is_empty() || !x.host_str().is_some_and(|h| PERMITIDOS.contains(&h)) {
        bail!("Dirección no permitida");
    }
    Ok(())
}
/// Descargas que pide la interfaz: solo archivos de Modrinth y de CurseForge.
pub fn descarga_permitida(u: &str) -> Result<()> {
    let x = url::Url::parse(u).map_err(|_| Error::new("Enlace no válido"))?;
    if x.scheme() != "https" || x.port().is_some() || x.host_str() != Some("cdn.modrinth.com") && !x.host_str().is_some_and(|h| ["edge.forgecdn.net", "mediafilez.forgecdn.net"].contains(&h)) {
        bail!("Enlace de descarga no permitido");
    }
    Ok(())
}
/// Servidores que un modpack de Modrinth puede usar, según la especificación de `.mrpack`.
pub fn descarga_de_modpack(u: &str) -> bool {
    url::Url::parse(u).is_ok_and(|x| x.scheme() == "https" && x.port().is_none() && matches!(x.host_str(), Some("cdn.modrinth.com" | "github.com" | "raw.githubusercontent.com" | "gitlab.com")))
}

/// Servidor alternativo de un archivo oficial. Solo se usa con la huella conocida: lo que llega se comprueba igual.
pub fn espejo(u: &str) -> Option<String> {
    const M: &str = "https://bmclapi2.bangbang93.com/";
    const R: [(&str, &str); 9] = [
        ("https://launchermeta.mojang.com/", ""), ("https://piston-meta.mojang.com/", ""), ("https://piston-data.mojang.com/", ""), ("https://resources.download.minecraft.net/", "assets/"),
        ("https://libraries.minecraft.net/", "maven/"), ("https://maven.minecraftforge.net/", "maven/"), ("https://files.minecraftforge.net/maven/", "maven/"), ("https://maven.neoforged.net/releases/", "maven/"), ("https://maven.fabricmc.net/", "maven/"),
    ];
    R.iter().find_map(|(a, b)| u.strip_prefix(a).map(|r| format!("{M}{b}{r}")))
}

/// `["a","b"]` codificado para un parámetro de dirección.
pub fn lista_url(v: &[&str]) -> String {
    url::form_urlencoded::byte_serialize(Value::from(v.to_vec()).to_string().as_bytes()).collect()
}
pub fn cod(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn servidores() {
        assert!(permitida("https://api.modrinth.com/v2/search?q=1").is_ok());
        for u in ["http://api.modrinth.com/", "https://api.modrinth.com.malo.net/", "https://u@api.modrinth.com/", "https://api.modrinth.com:8443/", "file:///c:/x", "https://127.0.0.1/", "x"] {
            assert!(permitida(u).is_err(), "{u}");
        }
        assert!(descarga_permitida("https://cdn.modrinth.com/a.jar").is_ok());
        assert!(descarga_permitida("https://otro.com/a.jar").is_err());
        assert!(!descarga_de_modpack("http://cdn.modrinth.com/a.jar"));
        assert_eq!(lista_url(&["1.21.1"]), "%5B%221.21.1%22%5D");
    }
}
