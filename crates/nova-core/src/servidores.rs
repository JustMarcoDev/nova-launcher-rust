//! Servidores de Minecraft: estado en vivo (el mismo ping que usa el juego), lista de populares y `servers.dat`.
use crate::error::{Error, Result};
use crate::nbt::{self, Tag};
use crate::{bail, candado, datos, Core};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct Popular {
    pub nombre: &'static str,
    pub host: &'static str,
    pub texto: &'static str,
    pub mc: &'static str,
    pub tipos: &'static [&'static str],
}
/// Lista de la pestaña Servidores.
pub const POPULARES: [Popular; 23] = [
    Popular { nombre: "Hypixel", host: "mc.hypixel.net", texto: "El servidor más grande: BedWars, SkyBlock, SkyWars y más", mc: "1.21.1", tipos: &["Minijuegos", "SkyBlock"] },
    Popular { nombre: "CubeCraft", host: "play.cubecraft.net", texto: "EggWars, SkyWars, Parkour y otros minijuegos", mc: "1.21.1", tipos: &["Minijuegos"] },
    Popular { nombre: "Wynncraft", host: "play.wynncraft.com", texto: "MMORPG con misiones, mazmorras y clases", mc: "1.21.1", tipos: &["RPG"] },
    Popular { nombre: "Minemen Club", host: "minemen.club", texto: "PvP competitivo y práctica de combate", mc: "1.8.9", tipos: &["PvP"] },
    Popular { nombre: "PikaNetwork", host: "play.pika-network.net", texto: "Survival, Skyblock, Practice y más modos", mc: "1.21.1", tipos: &["Survival", "PvP"] },
    Popular { nombre: "MC Complex", host: "hub.mc-complex.com", texto: "Más de 30 modos de juego en un solo lugar", mc: "1.21.1", tipos: &["Minijuegos"] },
    Popular { nombre: "Mineplex", host: "us.mineplex.com", texto: "El clásico de los minijuegos", mc: "1.21.1", tipos: &["Minijuegos"] },
    Popular { nombre: "2b2t", host: "2b2t.org", texto: "La anarquía más antigua: sin reglas", mc: "1.21.1", tipos: &["Anarquía"] },
    Popular { nombre: "Minehut", host: "minehut.com", texto: "Crea tu propio servidor gratis y entra en los de otros jugadores", mc: "1.21.1", tipos: &["Survival"] },
    Popular { nombre: "Manacube", host: "play.manacube.com", texto: "Survival, Skyblock y Prison con economía y eventos", mc: "1.21.1", tipos: &["Survival", "SkyBlock"] },
    Popular { nombre: "Mineland", host: "mineland.net", texto: "Minijuegos, supervivencia y modos personalizados", mc: "1.21.1", tipos: &["Minijuegos", "Survival"] },
    Popular { nombre: "Shotbow", host: "play.shotbow.net", texto: "PvP veterano: Annihilation, Mini Walls y más", mc: "1.21.1", tipos: &["PvP", "Minijuegos"] },
    Popular { nombre: "Origin Realms", host: "play.originrealms.com", texto: "Survival con mazmorras, clases y comercio", mc: "1.21.1", tipos: &["RPG", "Survival"] },
    Popular { nombre: "BlocksMC", host: "blocksmc.com", texto: "BedWars, SkyWars y minijuegos, también sin cuenta premium", mc: "1.21.1", tipos: &["Minijuegos"] },
    Popular { nombre: "JartexNetwork", host: "mc.jartexnetwork.com", texto: "PvP, Skyblock y minijuegos con mucha comunidad", mc: "1.21.1", tipos: &["PvP", "SkyBlock"] },
    Popular { nombre: "Rinaorc", host: "play.rinaorc.com", texto: "Minijuegos y modos originales en francés", mc: "1.21.1", tipos: &["Minijuegos"] },
    Popular { nombre: "EarthMC", host: "play.earthmc.net", texto: "Un mapa de la Tierra donde fundas naciones y ciudades", mc: "1.21.1", tipos: &["Survival"] },
    Popular { nombre: "DonutSMP", host: "donutsmp.net", texto: "SMP con economía, subastas y PvP", mc: "1.21.1", tipos: &["Survival", "PvP"] },
    Popular { nombre: "MineMalia", host: "play.minemalia.com", texto: "Survival, Skyblock y minijuegos en francés", mc: "1.21.1", tipos: &["Survival", "SkyBlock"] },
    Popular { nombre: "Cytooxien", host: "cytooxien.de", texto: "Minijuegos, BedWars y Survival en alemán", mc: "1.21.1", tipos: &["Minijuegos"] },
    Popular { nombre: "GommeHD", host: "gommehd.net", texto: "Uno de los más grandes de Europa: BedWars, SkyWars, Quake", mc: "1.21.1", tipos: &["Minijuegos"] },
    Popular { nombre: "DemocracyCraft", host: "democracycraft.net", texto: "Rol político: partidos, elecciones y economía", mc: "1.21.1", tipos: &["RPG"] },
    Popular { nombre: "BedWars Practice", host: "bedwarspractice.club", texto: "Practica BedWars y mejora tu PvP", mc: "1.21.1", tipos: &["PvP", "Minijuegos"] },
];

#[derive(Default)]
pub struct Memoria(Mutex<HashMap<String, (Instant, Value)>>);

fn varint(mut n: u32, o: &mut Vec<u8>) {
    while n > 0x7f {
        o.push(n as u8 | 0x80);
        n >>= 7;
    }
    o.push(n as u8);
}
fn paquete(b: &[u8]) -> Vec<u8> {
    let mut o = vec![];
    varint(b.len() as u32, &mut o);
    o.extend(b);
    o
}
fn leer_varint(r: &mut impl Read) -> Result<usize> {
    let mut n = 0u32;
    for k in 0..5 {
        let mut b = [0];
        r.read_exact(&mut b)?;
        n |= u32::from(b[0] & 0x7f) << (7 * k);
        if b[0] & 0x80 == 0 {
            return Ok(n as usize);
        }
    }
    bail!("Respuesta no válida")
}
fn leer_paquete(r: &mut impl Read) -> Result<Vec<u8>> {
    let n = leer_varint(r)?;
    if n > 2 << 20 {
        bail!("Respuesta no válida");
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    Ok(b)
}
fn plano(d: &Value) -> String {
    let mut o = d.as_str().or(d["text"].as_str()).unwrap_or("").to_string();
    d["extra"].as_array().into_iter().flatten().for_each(|x| o += &plano(x));
    o
}
fn sin_colores(s: &str) -> String {
    let mut o = String::new();
    let mut c = s.chars();
    while let Some(x) = c.next() {
        if x == '§' {
            c.next();
        } else {
            o.push(x);
        }
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect()
}
fn ping(host: &str, puerto: u16) -> Result<Value> {
    let (h, p) = srv(host).filter(|_| puerto == 25565).unwrap_or((host.into(), puerto));
    let dir = (h.as_str(), p).to_socket_addrs()?.next().ok_or_else(|| Error::new("Servidor no encontrado"))?;
    let t = Duration::from_secs(4);
    let mut s = TcpStream::connect_timeout(&dir, t)?;
    s.set_read_timeout(Some(t))?;
    s.set_write_timeout(Some(t))?;
    let mut b = vec![0];
    varint(765, &mut b);
    varint(h.len() as u32, &mut b);
    b.extend(h.as_bytes());
    b.extend(p.to_be_bytes());
    b.push(1);
    s.write_all(&[paquete(&b), paquete(&[0])].concat())?;
    let r = leer_paquete(&mut s)?;
    let mut c = r.get(1..).unwrap_or(&[]);
    let n = leer_varint(&mut c)?;
    let j: Value = serde_json::from_slice(c.get(..n).unwrap_or(c))?;
    let t0 = Instant::now();
    s.write_all(&paquete(&[1, 0, 0, 0, 0, 0, 0, 0, 0]))?;
    let ms = leer_paquete(&mut s).ok().map(|_| t0.elapsed().as_millis() as u64);
    Ok(json!({"online": true, "players": j["players"]["online"].as_u64().unwrap_or(0), "max": j["players"]["max"].as_u64().unwrap_or(0), "version": j["version"]["name"].as_str().unwrap_or(""),
        "motd": sin_colores(&plano(&j["description"])), "ping": ms, "icon": j["favicon"].as_str().unwrap_or("")}))
}

/// Registro SRV `_minecraft._tcp`: la dirección real de muchos servidores.
#[cfg(windows)]
fn srv(host: &str) -> Option<(String, u16)> {
    use windows_sys::Win32::NetworkManagement::Dns::{DnsFree, DnsFreeRecordList, DnsQuery_W, DNS_QUERY_STANDARD, DNS_RECORDW, DNS_TYPE_SRV};
    let n: Vec<u16> = format!("_minecraft._tcp.{host}").encode_utf16().chain([0]).collect();
    let mut p: *mut DNS_RECORDW = std::ptr::null_mut();
    // SAFETY: `n` acaba en cero; Windows reserva la lista, que se lee mientras vive y se libera aquí.
    unsafe {
        if DnsQuery_W(n.as_ptr(), DNS_TYPE_SRV, DNS_QUERY_STANDARD, std::ptr::null_mut(), &mut p as *mut _ as _, std::ptr::null_mut()) != 0 {
            return None;
        }
        let mut r = None;
        let mut q = p;
        while !q.is_null() {
            if (*q).wType == DNS_TYPE_SRV {
                let d = (*q).Data.SRV;
                let mut k = 0;
                while !d.pNameTarget.is_null() && k < 256 && *d.pNameTarget.add(k) != 0 {
                    k += 1;
                }
                r = Some((String::from_utf16_lossy(std::slice::from_raw_parts(d.pNameTarget, k)), d.wPort));
                break;
            }
            q = (*q).pNext;
        }
        DnsFree(p as _, DnsFreeRecordList);
        r.filter(|x| !x.0.is_empty())
    }
}
#[cfg(not(windows))]
fn srv(_: &str) -> Option<(String, u16)> {
    None
}

/// «servidor» o «servidor:puerto».
pub fn partir(s: &str) -> Option<(String, u16)> {
    let (h, p) = match s.trim().rsplit_once(':') {
        Some((h, p)) => (h, p.parse().ok().filter(|p| *p > 0)?),
        None => (s.trim(), 25565),
    };
    (!h.is_empty() && h.len() < 256 && h.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))).then(|| (h.to_string(), p))
}
pub fn clave(h: &str, p: u16) -> String {
    if p == 25565 { h.into() } else { format!("{h}:{p}") }
}

fn grupo<'a>(t: &'a Tag, k: &str) -> &'a str {
    t.get(k).map_or("", Tag::texto)
}
/// Añade servidores a la lista del juego sin tocar los que ya hay. Si el archivo no se entiende, no se toca.
pub fn anadir(dir: &Path, l: &[(String, String)]) -> Result<bool> {
    let f = dir.join("servers.dat");
    let mut r = match std::fs::read(&f) {
        Ok(b) => nbt::leer(&b)?,
        Err(_) => Tag::Grupo(vec![]),
    };
    let Tag::Grupo(g) = &mut r else { return Ok(false) };
    if !g.iter().any(|x| x.0 == "servers") {
        g.push(("servers".into(), Tag::Lista(10, vec![])));
    }
    let mut cambio = false;
    if let Some(Tag::Lista(e, sv)) = g.iter_mut().find(|x| x.0 == "servers").map(|x| &mut x.1) {
        for (n, ip) in l {
            if !sv.iter().any(|x| grupo(x, "ip").eq_ignore_ascii_case(ip)) {
                *e = 10;
                sv.push(Tag::Grupo(vec![("ip".into(), Tag::Texto(ip.clone())), ("name".into(), Tag::Texto(n.clone()))]));
                cambio = true;
            }
        }
    }
    if cambio {
        std::fs::create_dir_all(dir)?;
        let t = datos::con_sufijo(&f, ".tmp");
        std::fs::write(&t, nbt::escribir(&r))?;
        datos::mover(&t, &f)?;
    }
    Ok(cambio)
}
/// Nombre con el que se guardó un servidor en esa instancia.
pub fn nombre_de(dir: &Path, host: &str, puerto: u16) -> Option<String> {
    let r = nbt::leer(&std::fs::read(dir.join("servers.dat")).ok()?).ok()?;
    let Some(Tag::Lista(_, l)) = r.get("servers") else { return None };
    let (a, b) = (clave(host, puerto).to_lowercase(), format!("{host}:{puerto}").to_lowercase());
    l.iter().find(|x| [&a, &b].contains(&&grupo(x, "ip").to_lowercase())).map(|x| grupo(x, "name").to_string())
}

impl Core {
    pub fn estado_servidor(&self, s: &str) -> Value {
        let no = json!({"online": false, "players": 0, "icon": ""});
        let Some((h, p)) = partir(s) else { return no };
        if let Some(x) = candado(&self.servidores.0).get(s).filter(|x| x.0.elapsed() < Duration::from_secs(60)) {
            return x.1.clone();
        }
        let v = ping(&h, p).or_else(|_| {
            let r = self.red.json(&format!("https://api.mcsrvstat.us/3/{}", clave(&h, p)))?;
            Ok::<_, Error>(json!({"online": r["online"] == true, "players": r["players"]["online"].as_u64().unwrap_or(0), "max": r["players"]["max"].as_u64().unwrap_or(0), "version": r["version"].as_str().unwrap_or(""),
                "motd": "", "ping": null, "icon": r["icon"].as_str().unwrap_or("")}))
        }).unwrap_or(no);
        candado(&self.servidores.0).insert(s.into(), (Instant::now(), v.clone()));
        v
    }
    /// Pregunta a varios a la vez.
    pub fn estado_servidores(&self, l: &Value) -> Value {
        let mut l: Vec<&str> = l.as_array().into_iter().flatten().filter_map(Value::as_str).take(200).collect();
        l.sort();
        l.dedup();
        let sig = std::sync::atomic::AtomicUsize::new(0);
        let r = Mutex::new(json!({}));
        std::thread::scope(|s| {
            for _ in 0..l.len().min(12) {
                s.spawn(|| while let Some(k) = l.get(sig.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let v = self.estado_servidor(k);
                    candado(&r)[*k] = v;
                });
            }
        });
        r.into_inner().unwrap_or_else(|e| e.into_inner())
    }
    /// Servidores propios: `(nombre, host, puerto)`.
    pub fn mis_servidores(&self) -> Vec<(String, String, u16)> {
        self.cfg()["myServers"].as_array().into_iter().flatten().filter_map(|s| {
            let p = s["port"].as_u64().or(s["port"].as_str().and_then(|x| x.parse().ok())).and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).unwrap_or(25565);
            let (h, p) = partir(&clave(s["host"].as_str()?, p))?;
            Some((s["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&h).to_string(), h, p))
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn servers_dat() {
        let d = tempfile::tempdir().unwrap();
        let l = [("Mío".to_string(), "play.x.net".to_string()), ("Otro".into(), "y.net:25570".into())];
        assert!(anadir(d.path(), &l).unwrap());
        assert!(!anadir(d.path(), &[("Z".into(), "PLAY.x.net".into())]).unwrap());
        assert_eq!(nombre_de(d.path(), "play.x.net", 25565).unwrap(), "Mío");
        assert_eq!(nombre_de(d.path(), "y.net", 25570).unwrap(), "Otro");
        assert!(nombre_de(d.path(), "y.net", 25565).is_none());
        std::fs::write(d.path().join("servers.dat"), "roto").unwrap();
        assert!(anadir(d.path(), &l).is_err(), "un archivo que no se entiende no se pisa");
    }
    #[test]
    fn direcciones() {
        assert_eq!(partir("a.net:123").unwrap(), ("a.net".into(), 123));
        assert_eq!(partir(" a.net ").unwrap(), ("a.net".into(), 25565));
        assert!(partir("a.net:0").is_none() && partir("a b").is_none() && partir("").is_none() && partir("http://x").is_none());
        assert_eq!(sin_colores(&plano(&json!({"text": "§aHola", "extra": [" §lmundo", {"text": "!"}]}))), "Hola mundo!");
        assert!(POPULARES.iter().all(|s| partir(s.host).is_some()));
    }
    #[test]
    fn ping_local() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let p = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            leer_paquete(&mut s).unwrap();
            leer_paquete(&mut s).unwrap();
            let j = br#"{"players":{"online":7,"max":20},"version":{"name":"1.21"},"description":"hola"}"#;
            let mut b = vec![0];
            varint(j.len() as u32, &mut b);
            b.extend(j);
            s.write_all(&paquete(&b)).unwrap();
            let x = leer_paquete(&mut s).unwrap();
            s.write_all(&paquete(&x)).unwrap();
        });
        let r = ping("127.0.0.1", p).unwrap();
        assert_eq!((&r["players"], &r["motd"]), (&json!(7), &json!("hola")));
    }
}
