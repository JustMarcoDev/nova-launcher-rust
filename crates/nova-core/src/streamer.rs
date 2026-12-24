//! Overlay para OBS: una página que solo se sirve a este PC (127.0.0.1) con lo que se está jugando, en vivo.
use crate::{candado, cuentas, datos, servidores, Core};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

const PUERTO: u16 = 7777;

#[derive(Default, Clone)]
struct Partida {
    abierta: bool,
    inicio: u64,
    jugador: String,
    mc: String,
    con: String,
    servidor: String,
    ip: String,
    solo: bool,
}
#[derive(Default)]
pub struct Memoria {
    partida: Mutex<Partida>,
    servidor: Mutex<Option<(u16, Arc<AtomicBool>)>>,
    fallo: Mutex<String>,
}

pub fn puerto(c: &Value) -> u16 {
    c["streamerPort"].as_u64().or(c["streamerPort"].as_str().and_then(|x| x.parse().ok())).filter(|p| (1024..=65535).contains(p)).map_or(PUERTO, |p| p as u16)
}
/// Dirección de la fuente de navegador, sin los valores que ya son los normales.
pub fn direccion(c: &Value) -> String {
    let mut q = vec![];
    if let Some(p) = c["stPos"].as_str().filter(|p| POSICIONES.contains(p) && *p != "tl") {
        q.push(format!("pos={p}"));
    }
    if let Some(s) = c["stScale"].as_f64().filter(|s| *s != 100.0 && (50.0..=200.0).contains(s)) {
        q.push(format!("scale={}", s / 100.0));
    }
    if let Some(k) = c["stColor"].as_str().and_then(color) {
        q.push(format!("color={}", &k[1..]));
    }
    format!("http://127.0.0.1:{}/overlay{}{}", puerto(c), if q.is_empty() { "" } else { "?" }, q.join("&"))
}
const POSICIONES: [&str; 6] = ["tl", "tc", "tr", "bl", "bc", "br"];
fn color(c: &str) -> Option<String> {
    (c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{c}"))
}
/// Todo lo que viene de la dirección se comprueba antes de ponerlo en la página.
fn pagina(q: &str, acento: &str) -> String {
    let v = |k: &str| url::form_urlencoded::parse(q.as_bytes()).find(|x| x.0 == k).map(|x| x.1.into_owned()).unwrap_or_default();
    let n = |k: &str, a: f64, b: f64| v(k).parse().ok().filter(|x| (a..=b).contains(x)).unwrap_or(1.0).to_string();
    let uno = |k: &str, l: &[&str], def: &str| l.iter().find(|x| **x == v(k)).unwrap_or(&def).to_string();
    include_str!("../recursos/overlay.html").replace("@ESCALA@", &n("scale", 0.5, 2.0)).replace("@OPACIDAD@", &n("op", 0.2, 1.0)).replace("@COLOR@", &color(&v("color")).unwrap_or(acento.into()))
        .replace("@ESTILO@", &uno("estilo", &["barra", "tarjeta", "esquina"], "tarjeta")).replace("@POS@", &uno("pos", &POSICIONES, "tl"))
}
/// «Connecting to servidor, puerto» del registro de Minecraft.
fn conectando(l: &str) -> Option<(&str, u16)> {
    let (h, p) = l.split_once("Connecting to ")?.1.split_once(", ")?;
    let n = p.bytes().take_while(u8::is_ascii_digit).count();
    (!h.is_empty() && h.len() < 256 && h.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))).then_some(())?;
    Some((h, p[..n].parse().ok()?))
}
fn con_puerto(h: &str, p: u16) -> String {
    if p == 25565 { h.into() } else { format!("{h}:{p}") }
}

impl Core {
    pub(crate) fn empieza_overlay(&self, jugador: &str, mc: &str, con: &str, servidor: Option<(&str, &str)>) {
        let (n, h) = servidor.unwrap_or(("", ""));
        *candado(&self.streamer.partida) = Partida { abierta: true, inicio: datos::ahora_ms(), jugador: jugador.into(), mc: mc.into(), con: con.into(), servidor: if n.is_empty() { h.into() } else { n.into() }, ip: h.into(), solo: false };
    }
    pub(crate) fn acaba_overlay(&self) {
        *candado(&self.streamer.partida) = Partida::default();
    }
    /// Una línea del registro del juego: dice cuándo se entra a un servidor o a un mundo propio.
    pub(crate) fn linea_overlay(&self, l: &str, id: &str) {
        if l.contains("Starting integrated minecraft server") {
            let mut p = candado(&self.streamer.partida);
            (p.solo, p.servidor, p.ip) = (true, String::new(), String::new());
        } else if let Some((h, puerto)) = conectando(l) {
            let ip = con_puerto(h, puerto);
            let igual = candado(&self.streamer.partida).ip.eq_ignore_ascii_case(&ip);
            let n = self.mis_servidores().into_iter().find(|s| s.1.eq_ignore_ascii_case(h) && s.2 == puerto).map(|s| s.0).or_else(|| servidores::nombre_de(&self.dir_ins(id), h, puerto));
            let mut p = candado(&self.streamer.partida);
            p.solo = false;
            if !igual || p.servidor.is_empty() {
                p.servidor = n.filter(|n| !n.is_empty()).unwrap_or(h.into());
            }
            p.ip = ip;
        }
    }
    fn estado_overlay(&self) -> Value {
        let (p, c) = (candado(&self.streamer.partida).clone(), self.cfg());
        let m = datos::leer_json(&self.dir_nova().join("estado.json")).unwrap_or(Value::Null);
        let del_mod = p.abierta && m["ts"].as_u64().unwrap_or(0) >= p.inicio;
        let (mut sv, mut ip, mut solo) = (p.servidor.clone(), p.ip.clone(), p.solo);
        if del_mod {
            match m["server"].as_str().unwrap_or("") {
                _ if m["inWorld"] != true => (sv, ip, solo) = (String::new(), String::new(), false),
                "Un jugador" => (sv, ip, solo) = (String::new(), String::new(), true),
                "" | "Multijugador" => {}
                n => sv = n.into(),
            }
        }
        if solo {
            sv = "Un jugador".into();
        }
        let ver = |k: &str| c[k] != false;
        json!({"live": p.abierta, "player": p.jugador, "version": p.mc, "launcher": p.con, "start": p.inicio, "server": sv, "ip": if c["stIp"] == true { ip } else { String::new() }, "fps": if del_mod { m["fps"].clone() } else { json!(0) },
            "show": {"head": ver("stHead"), "server": ver("stSrv"), "ip": c["stIp"] == true, "time": ver("stTime"), "ver": ver("stVer")}})
    }
    /// Cabeza de la skin en 8×8 (la página la agranda sin suavizar).
    fn cabeza(&self) -> Option<Vec<u8>> {
        let a = cuentas::estado(&self.cfg()).1;
        let f = self.skin_elegida(a["id"].as_str()?).or_else(|| Some(self.skin_guardada(a["name"].as_str()?)).filter(|p| a["type"] == "microsoft" && p.is_file()))?;
        let im = image::open(f).ok()?.to_rgba8();
        let mut o = image::imageops::crop_imm(&im, 8, 8, 8, 8).to_image();
        image::imageops::overlay(&mut o, &image::imageops::crop_imm(&im, 40, 8, 8, 8).to_image(), 0, 0);
        let mut b = Cursor::new(vec![]);
        o.write_to(&mut b, image::ImageFormat::Png).ok()?;
        Some(b.into_inner())
    }
    pub fn ver_streamer(&self) -> Value {
        let c = self.cfg();
        json!({"on": candado(&self.streamer.servidor).is_some(), "url": direccion(&c), "err": *candado(&self.streamer.fallo)})
    }
    /// Abre o cierra el servidor según el ajuste.
    pub fn arrancar_streamer(self: &Arc<Self>) {
        let c = self.cfg();
        let (quiero, p) = (c["streamer"] == true, puerto(&c));
        let mut s = candado(&self.streamer.servidor);
        if let Some((viejo, fin)) = s.as_ref().filter(|x| !quiero || x.0 != p) {
            fin.store(true, SeqCst);
            // despierta al hilo que espera visitas para que se cierre
            let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], *viejo).into(), Duration::from_millis(300));
            *s = None;
        }
        candado(&self.streamer.fallo).clear();
        if !quiero || s.is_some() {
            return;
        }
        match TcpListener::bind(("127.0.0.1", p)) {
            Ok(l) => {
                let fin = Arc::new(AtomicBool::new(false));
                *s = Some((p, fin.clone()));
                let c = Arc::downgrade(self);
                std::thread::spawn(move || escuchar(&l, &c, &fin));
            }
            Err(e) => *candado(&self.streamer.fallo) = if e.kind() == std::io::ErrorKind::AddrInUse { format!("El puerto {p} está ocupado") } else { e.to_string() },
        }
    }
}

fn escuchar(l: &TcpListener, c: &Weak<Core>, fin: &Arc<AtomicBool>) {
    let vivas = Arc::new(AtomicUsize::new(0));
    for s in l.incoming() {
        if fin.load(SeqCst) || c.strong_count() == 0 {
            return;
        }
        let Ok(s) = s else { continue };
        if vivas.load(SeqCst) >= 16 {
            continue;
        }
        vivas.fetch_add(1, SeqCst);
        let (c, fin, v) = (c.clone(), fin.clone(), vivas.clone());
        std::thread::spawn(move || {
            let _ = responder(s, &c, &fin);
            v.fetch_sub(1, SeqCst);
        });
    }
}
fn responder(mut s: TcpStream, c: &Weak<Core>, fin: &AtomicBool) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut r = BufReader::new(s.try_clone()?.take(16_384));
    let (mut l, mut host) = (String::new(), String::new());
    r.read_line(&mut l)?;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':').filter(|x| x.0.eq_ignore_ascii_case("host")) {
            let _ = k;
            host = v.trim().rsplit_once(':').map_or(v.trim(), |x| x.0).to_string();
        }
    }
    let mut enviar = |est: &str, tipo: &str, b: &[u8]| {
        s.write_all(format!("HTTP/1.1 {est}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", b.len()).as_bytes())?;
        s.write_all(b)
    };
    let mut p = l.split_whitespace();
    let (Some("GET"), Some(u), Some(core)) = (p.next(), p.next(), c.upgrade()) else { return enviar("405 Method Not Allowed", "text/plain", b"") };
    // una página de internet no puede leer esto haciéndose pasar por este PC
    if host != "127.0.0.1" && host != "localhost" {
        return enviar("403 Forbidden", "text/plain", b"");
    }
    let (ruta, q) = u.split_once('?').unwrap_or((u, ""));
    match ruta {
        "/overlay" => {
            let a = core.menu()["accent"].as_i64().map_or("#8b6cff".into(), |a| format!("#{:06x}", a as u32 & 0xff_ffff));
            enviar("200 OK", "text/html; charset=utf-8", pagina(q, &a).as_bytes())
        }
        "/estado" => enviar("200 OK", "application/json", core.estado_overlay().to_string().as_bytes()),
        "/cabeza.png" => match core.cabeza() {
            Some(b) => enviar("200 OK", "image/png", &b),
            None => enviar("404 Not Found", "text/plain", b""),
        },
        "/eventos" => {
            drop(core);
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\nretry: 2000\n\n")?;
            let mut antes = String::new();
            while !fin.load(SeqCst) {
                let Some(e) = c.upgrade().map(|c| c.estado_overlay().to_string()) else { break };
                s.write_all(if e == antes { ": .\n\n".into() } else { format!("data: {e}\n\n") }.as_bytes())?;
                antes = e;
                std::thread::sleep(Duration::from_secs(1));
            }
            Ok(())
        }
        _ => enviar("404 Not Found", "text/plain", b""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    fn pedir(p: u16, r: &str, host: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", p)).unwrap();
        write!(s, "GET {r} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut o = vec![];
        let _ = s.read_to_end(&mut o);
        String::from_utf8_lossy(&o).into_owned()
    }
    #[test]
    fn overlay_en_vivo() {
        let (_d, c) = core();
        let p = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().max(1024);
        c.cambiar_cfg(|x| { x["streamer"] = json!(true); x["streamerPort"] = json!(p); x["stIp"] = json!(true); Ok(()) }).unwrap();
        c.arrancar_streamer();
        assert_eq!(c.ver_streamer()["on"], true, "{}", c.ver_streamer());
        c.empieza_overlay("Ana", "1.21.1", "Nova", Some(("Mi server", "play.x.net")));
        c.linea_overlay("[Render thread/INFO]: Connecting to otro.net, 25570", "x");
        let e = pedir(p, "/estado", &format!("127.0.0.1:{p}"));
        assert!(e.contains(r#""server":"otro.net""#) && e.contains(r#""ip":"otro.net:25570""#), "{e}");
        c.linea_overlay("Starting integrated minecraft server version 1.21.1", "x");
        assert!(pedir(p, "/estado", "localhost").contains("Un jugador"));
        assert!(pedir(p, "/estado", "malo.net").starts_with("HTTP/1.1 403"));
        assert!(pedir(p, "/overlay?pos=br&color=zz\"><script>", "localhost").contains("p-br"));
        assert!(!pedir(p, "/overlay?pos=\"><b>&estilo=<x>", "localhost").contains("\"><b>"));
        c.cambiar_cfg(|x| { x["streamer"] = json!(false); Ok(()) }).unwrap();
        c.arrancar_streamer();
        std::thread::sleep(Duration::from_millis(200));
        assert!(TcpListener::bind(("127.0.0.1", p)).is_ok(), "al apagarlo se suelta el puerto");
    }
    #[test]
    fn direcciones() {
        assert_eq!(direccion(&json!({})), "http://127.0.0.1:7777/overlay");
        assert_eq!(direccion(&json!({"stPos": "br", "stScale": 150, "stColor": "4f8cff", "streamerPort": 8000})), "http://127.0.0.1:8000/overlay?pos=br&scale=1.5&color=4f8cff");
        assert_eq!(conectando("x: Connecting to a.b, 25565"), Some(("a.b", 25565)));
        assert_eq!(conectando("Connecting to a b, 1"), None);
    }
}
