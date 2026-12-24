//! «Mostrar en Discord a qué juegas»: habla con el Discord abierto en este PC por su tubería local.
use crate::error::{Error, Result};
use crate::{candado, Core};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Identificador público de la aplicación de Discord de Nova Launcher.
const CLIENTE: &str = "1559289890636824597";
const DESCARGA: &str = "https://github.com/JustMarcoDev/nova-launcher-rust/releases/latest";

#[derive(Default)]
pub struct Memoria {
    /// Mientras existe, hay un hilo conectado; al soltarlo, se desconecta.
    hilo: Mutex<Option<Sender<()>>>,
    actividad: Mutex<Value>,
    estado: Mutex<Value>,
}

fn escribir(f: &mut (impl Write + ?Sized), op: u32, v: &Value) -> Result<()> {
    let b = v.to_string();
    let mut m = op.to_le_bytes().to_vec();
    m.extend((b.len() as u32).to_le_bytes());
    m.extend(b.as_bytes());
    Ok(f.write_all(&m)?)
}
fn leer(f: &mut (impl Read + ?Sized)) -> Result<(u32, Value)> {
    let mut c = [0u8; 8];
    f.read_exact(&mut c)?;
    let n = |i: usize| u32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
    if n(4) > 1 << 20 {
        return Err(Error::new("respuesta no válida"));
    }
    let mut b = vec![0; n(4) as usize];
    f.read_exact(&mut b)?;
    Ok((n(0), serde_json::from_slice(&b).unwrap_or(Value::Null)))
}
fn conectar() -> Result<(File, String)> {
    let mut f = (0..10).find_map(|i| File::options().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok()).ok_or_else(|| Error::new("Abre Discord en el PC"))?;
    escribir(&mut f, 0, &json!({"v": 1, "client_id": CLIENTE}))?;
    let (op, v) = leer(&mut f)?;
    if op != 1 || v["evt"] != "READY" {
        return Err(Error::new("Discord no aceptó la conexión"));
    }
    Ok((f, v["data"]["user"]["username"].as_str().unwrap_or("").into()))
}
fn mensaje(a: &Value, n: u32) -> Value {
    let v = concat!("Nova Launcher v", env!("CARGO_PKG_VERSION"));
    let mut x = if a.is_object() { a.clone() } else { json!({"details": "En el launcher", "state": v}) };
    x["assets"] = json!({"large_image": "logo", "large_text": v});
    x["buttons"] = json!([{"label": "Descargar Nova Launcher", "url": DESCARGA}]);
    x["instance"] = json!(false);
    json!({"cmd": "SET_ACTIVITY", "nonce": n.to_string(), "args": {"pid": std::process::id(), "activity": x}})
}

impl Core {
    fn estado_discord(&self, v: Value) {
        *candado(&self.discord.estado) = v.clone();
        self.host.emitir("discord:state", v);
    }
    pub fn ver_discord(&self) -> Value {
        Some(candado(&self.discord.estado).clone()).filter(Value::is_object).unwrap_or(json!({"s": "off"}))
    }
    /// Qué se enseña: `null` es «En el launcher».
    pub fn actividad(&self, a: Value) {
        *candado(&self.discord.actividad) = a;
        if let Some(t) = &*candado(&self.discord.hilo) {
            let _ = t.send(());
        }
    }
    /// Conecta o desconecta según el ajuste.
    pub fn arrancar_discord(self: &Arc<Self>) {
        let mut h = candado(&self.discord.hilo);
        if self.cfg()["discord"] == false {
            *h = None;
            drop(h);
            return self.estado_discord(json!({"s": "off"}));
        }
        if h.is_some() {
            return;
        }
        let (tx, rx) = channel();
        *h = Some(tx);
        drop(h);
        self.estado_discord(json!({"s": "connecting"}));
        let c = Arc::downgrade(self);
        std::thread::spawn(move || {
            let mut n = 0;
            loop {
                let r = (|| -> Result<bool> {
                    let (mut f, u) = conectar()?;
                    c.upgrade().ok_or(Error::cancelado())?.estado_discord(json!({"s": "on", "user": u}));
                    let mut cambia = true;
                    loop {
                        if cambia {
                            n += 1;
                            let a = candado(&c.upgrade().ok_or(Error::cancelado())?.discord.actividad).clone();
                            escribir(&mut f, 1, &mensaje(&a, n))?;
                        } else {
                            // sin nada nuevo que enseñar, un «ping» para saber si Discord sigue abierto
                            escribir(&mut f, 3, &json!({}))?;
                        }
                        if leer(&mut f)?.0 == 2 {
                            return Err(Error::new("Discord se cerró"));
                        }
                        match rx.recv_timeout(Duration::from_secs(20)) {
                            Ok(()) => cambia = true,
                            Err(RecvTimeoutError::Timeout) => cambia = false,
                            Err(RecvTimeoutError::Disconnected) => return Ok(true),
                        }
                    }
                })();
                let Some(c) = c.upgrade() else { return };
                match r {
                    Ok(_) => return,
                    Err(e) if e.cancelado => return,
                    Err(e) => c.estado_discord(json!({"s": "error", "msg": if e.msg.contains("Discord") { e.msg } else { "Discord se cerró".into() }})),
                }
                drop(c);
                if let Err(RecvTimeoutError::Disconnected) = rx.recv_timeout(Duration::from_secs(15)) {
                    return;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tramas() {
        let mut b = vec![];
        escribir(&mut b, 1, &mensaje(&json!({"details": "Jugando a Minecraft 1.21", "timestamps": {"start": 5}}), 3)).unwrap();
        let (op, v) = leer(&mut &b[..]).unwrap();
        assert_eq!((op, &v["cmd"], &v["args"]["activity"]["timestamps"]["start"]), (1, &json!("SET_ACTIVITY"), &json!(5)));
        assert_eq!(mensaje(&Value::Null, 1)["args"]["activity"]["details"], "En el launcher");
        assert!(leer(&mut &[1u8, 0, 0, 0, 255, 255, 255, 255][..]).is_err());
    }
}
