//! Inicio de sesión con Microsoft en el navegador (código + PKCE) y paso por Xbox hasta la sesión de Minecraft.
//!
//! Hace falta el identificador de una aplicación de Azure propia, autorizada por Mojang. No es un secreto, pero es de cada
//! proyecto: se da al compilar (`NOVA_MS_CLIENT_ID`) o en el archivo `nova-microsoft.txt` de la carpeta de datos.
use crate::bail;
use crate::error::{Error, Result};
use crate::{cuentas, red, Core};
use base64::{prelude::BASE64_URL_SAFE_NO_PAD as B64U, Engine};
use serde_json::{json, Value};
use sha2::Digest;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

const AUT: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const PERMISOS: &str = "XboxLive.signin offline_access";

/// Datos de sesión que se pasan al juego. No implementa `Debug` para que no acabe en un registro.
pub struct Sesion {
    pub nombre: String,
    pub uuid: String,
    pub token: String,
    pub xuid: String,
    pub microsoft: bool,
}
impl Sesion {
    pub fn offline(nombre: &str) -> Self {
        Sesion { nombre: nombre.into(), uuid: cuentas::uuid_offline(nombre), token: "0".into(), xuid: String::new(), microsoft: false }
    }
}

fn azar() -> Result<String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|_| Error::new("No se pudo iniciar sesión"))?;
    Ok(B64U.encode(b))
}

impl Core {
    fn cliente_ms(&self) -> Result<String> {
        let f = std::fs::read_to_string(self.root.join("nova-microsoft.txt")).unwrap_or_default();
        let id = [f.trim(), option_env!("NOVA_MS_CLIENT_ID").unwrap_or("")].into_iter().find(|x| !x.is_empty()).unwrap_or("").to_string();
        if id.len() != 36 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            bail!("Esta copia del launcher todavía no puede iniciar sesión con Microsoft: falta registrar su aplicación (mira «Cuentas de Microsoft» en el LÉEME). Mientras tanto puedes usar una cuenta sin conexión");
        }
        Ok(id)
    }

    /// Abre el navegador, espera la respuesta en este mismo PC y guarda la cuenta.
    pub fn iniciar_sesion(&self) -> Result<Value> {
        let id = self.cliente_ms()?;
        let Some(_t) = self.turno("login") else { bail!("Ya hay un inicio de sesión abierto en el navegador") };
        let l = TcpListener::bind("127.0.0.1:0")?;
        l.set_nonblocking(true)?;
        let vuelta = format!("http://localhost:{}", l.local_addr()?.port());
        let (secreto, estado) = (azar()?, azar()?);
        let reto = B64U.encode(sha2::Sha256::digest(secreto.as_bytes()));
        let u = url::Url::parse_with_params(&format!("{AUT}/authorize"), &[
            ("client_id", id.as_str()), ("response_type", "code"), ("redirect_uri", &vuelta), ("scope", PERMISOS), ("state", &estado),
            ("code_challenge", &reto), ("code_challenge_method", "S256"), ("prompt", "select_account"),
        ]).map_err(|_| Error::new("No se pudo iniciar sesión"))?;
        self.host.abrir_enlace(u.as_str())?;
        self.estado("Continúa en el navegador…");
        let code = esperar_codigo(&l, &estado, Duration::from_secs(300))?;
        self.host.ventana(crate::Ventana::Mostrar);
        self.estado("Iniciando sesión…");
        let t = self.ms_token(&[("client_id", &id), ("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &vuelta), ("code_verifier", &secreto)])?;
        let (s, refresco) = self.sesion_minecraft(&t)?;
        cuentas::guardar_microsoft(self, &s.nombre, &s.uuid, &refresco, true)
    }

    /// Sesión para jugar con una cuenta guardada; renueva el permiso y lo vuelve a guardar cifrado.
    pub fn renovar_sesion(&self, cuenta: &Value) -> Result<Sesion> {
        let id = self.cliente_ms()?;
        let r = cuentas::descifrar(cuenta["token"].as_str().unwrap_or("")).ok_or_else(|| Error { http: Some(400), ..Error::new("sesión caducada") })?;
        let t = self.ms_token(&[("client_id", &id), ("grant_type", "refresh_token"), ("refresh_token", &r), ("scope", PERMISOS)])?;
        let (s, refresco) = self.sesion_minecraft(&t)?;
        cuentas::guardar_microsoft(self, &s.nombre, &s.uuid, &refresco, false)?;
        Ok(s)
    }

    fn ms_token(&self, f: &[(&str, &str)]) -> Result<Value> {
        red::leer(self.red.http.post(format!("{AUT}/token")).form(f).send()?)
    }

    fn sesion_minecraft(&self, t: &Value) -> Result<(Sesion, String)> {
        let (Some(at), Some(rt)) = (t["access_token"].as_str(), t["refresh_token"].as_str()) else { bail!("Microsoft no devolvió la sesión") };
        let x = self.red.post("https://user.auth.xboxlive.com/user/authenticate", &json!({
            "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={at}")}, "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"
        }))?;
        let r = self.red.http.post("https://xsts.auth.xboxlive.com/xsts/authorize").json(&json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [x["Token"]]}, "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"
        })).send()?;
        if r.status().as_u16() == 401 {
            let e: Value = r.json().unwrap_or(Value::Null);
            bail!("{}", error_xbox(e["XErr"].as_u64().unwrap_or(0)));
        }
        let x = red::leer(r)?;
        let (Some(tok), Some(uhs)) = (x["Token"].as_str(), x["DisplayClaims"]["xui"][0]["uhs"].as_str()) else { bail!("Xbox no devolvió la sesión") };
        let m = self.red.post("https://api.minecraftservices.com/authentication/login_with_xbox", &json!({"identityToken": format!("XBL3.0 x={uhs};{tok}")})).map_err(|e| {
            if e.http == Some(403) { Error::new("Mojang todavía no ha autorizado esta aplicación para iniciar sesión en Minecraft") } else { e }
        })?;
        let mt = m["access_token"].as_str().ok_or_else(|| Error::new("Minecraft no devolvió la sesión"))?;
        let p = red::leer(self.red.http.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(mt).send()?).map_err(|e| {
            if e.http == Some(404) { Error::new("Esta cuenta de Microsoft no tiene Minecraft: Java Edition (o todavía no ha elegido nombre)") } else { e }
        })?;
        match (p["name"].as_str(), p["id"].as_str()) {
            (Some(n), Some(u)) if cuentas::nombre_ok(n) => Ok((Sesion { nombre: n.into(), uuid: u.into(), token: mt.into(), xuid: x["DisplayClaims"]["xui"][0]["xid"].as_str().unwrap_or("").into(), microsoft: true }, rt.into())),
            _ => bail!("No se pudo leer el perfil de Minecraft"),
        }
    }
}

fn error_xbox(c: u64) -> &'static str {
    match c {
        2148916233 => "Esta cuenta de Microsoft no tiene perfil de Xbox. Créalo en xbox.com y vuelve a intentarlo",
        2148916235 => "Xbox Live no está disponible en tu país",
        2148916236 | 2148916237 => "La cuenta necesita verificar la edad en xbox.com",
        2148916238 => "Es una cuenta infantil: una persona adulta tiene que añadirla a su familia de Microsoft",
        _ => "Xbox no aceptó la cuenta",
    }
}

/// Espera la vuelta del navegador. Solo vale la que trae el `state` de este intento.
fn esperar_codigo(l: &TcpListener, estado: &str, max: Duration) -> Result<String> {
    let fin = Instant::now() + max;
    while Instant::now() < fin {
        let mut s = match l.accept() {
            Ok((s, _)) => s,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        let _ = s.set_nonblocking(false);
        let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
        let mut b = [0u8; 8192];
        let n = s.read(&mut b).unwrap_or(0);
        let q = String::from_utf8_lossy(&b[..n]).into_owned();
        let ruta = q.lines().next().unwrap_or("").split(' ').nth(1).unwrap_or("");
        let u = url::Url::parse(&format!("http://localhost{ruta}")).ok();
        let v = |k: &str| u.as_ref().and_then(|u| u.query_pairs().find(|x| x.0 == k).map(|x| x.1.into_owned()));
        let bien = v("state").as_deref() == Some(estado);
        let m = if bien { "Ya puedes volver a Nova Launcher." } else { "Nada que ver aquí." };
        let h = format!("<!doctype html><meta charset=utf-8><title>Nova Launcher</title><p style=\"font:18px sans-serif;margin:3em\">{m}</p>");
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{h}", h.len());
        if bien {
            return v("code").ok_or_else(|| Error::new("Inicio de sesión cancelado"));
        }
    }
    bail!("Se acabó el tiempo para iniciar sesión. Vuelve a intentarlo")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pide(a: std::net::SocketAddr, r: &str) {
        let mut s = std::net::TcpStream::connect(a).unwrap();
        s.write_all(format!("GET {r} HTTP/1.1\r\n\r\n").as_bytes()).unwrap();
        let _ = s.read_to_string(&mut String::new());
    }
    #[test]
    fn solo_vale_el_estado_propio() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let a = l.local_addr().unwrap();
        let h = std::thread::spawn(move || {
            pide(a, "/favicon.ico");
            pide(a, "/?code=FALSO&state=otro");
            pide(a, "/?code=BUENO&state=mio");
        });
        assert_eq!(esperar_codigo(&l, "mio", Duration::from_secs(10)).unwrap(), "BUENO");
        h.join().unwrap();
    }
    #[test]
    fn sin_identificador_lo_explica() {
        let (_d, c) = crate::pruebas::core();
        if option_env!("NOVA_MS_CLIENT_ID").is_none() {
            assert!(c.iniciar_sesion().unwrap_err().msg.contains("registrar"));
        }
        // los de Microsoft Entra son un UUID; cualquier otro no sirve
        std::fs::write(c.root.join("nova-microsoft.txt"), "no-es-un-id").unwrap();
        assert!(c.iniciar_sesion().is_err());
    }
}
