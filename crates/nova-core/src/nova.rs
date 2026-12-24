//! Menú de Nova dentro del juego: archivos firmados, el mod, sus fondos y lo que el launcher y el juego se cuentan.
//!
//! El mod es el mismo del Nova Launcher original (Java, como todos los mods de Minecraft): se descarga de sus versiones
//! publicadas y solo se usa si la lista está firmada y su huella coincide.
use crate::descargas::Opc;
use crate::error::{Error, Result};
use crate::{nova_huellas, bail, candado, cuentas, datos, nvb, sistema, Core};
use base64::{prelude::BASE64_STANDARD as B64, Engine};
use serde_json::{json, Map, Value};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Versión del Nova Launcher original a la que equivale esta: el mod y sus listas la usan para saber qué puede hacer el launcher.
pub const COMPAT: &str = "0.2.20-beta.6";
const REPO: &str = "https://github.com/JustMarcoDev/nova-launcher/releases/";
/// Clave pública ed25519 con la que el Nova Launcher original firma lo que publica.
const CLAVE: &str = "t/HYi6UWaMsK1m5iqh2mGD6hHml+LbN2X1r4mon7pJY=";
const HORA: u64 = 3_600_000;

pub const VERSIONES: [&str; 24] = [
    "1.20", "1.20.1", "1.20.2", "1.20.3", "1.20.4", "1.20.5", "1.20.6", "1.21", "1.21.1", "1.21.2", "1.21.3", "1.21.4", "1.21.5", "1.21.6", "1.21.7", "1.21.8", "1.21.9", "1.21.10", "1.21.11", "26.1",
    "26.1.1", "26.1.2", "26.2", "26.3",
];
/// Fondos publicados aparte: id, archivo y nombre.
pub const REMOTOS: [(&str, &str, &str); 3] = [("hole", "nova-bg.nvb", "Agujero negro"), ("nebula", "nova-nebulosa.nvb", "Nebulosa"), ("earth", "nova-earth.nvb", "Earth")];
pub const ACENTOS: [u32; 8] = [0xFF8B6CFF, 0xFF4D8BFF, 0xFF2FD3E0, 0xFF3DDC84, 0xFFFF5FA8, 0xFFFF9A3D, 0xFFFF4D5E, 0xFFDADAF0];
const HUD: [&str; 10] = ["fps", "cps", "xyz", "keys", "state", "armor", "pots", "clock", "compass", "session"];

#[derive(Default)]
pub struct Memoria {
    remota: Mutex<Option<Value>>,
    bajando: Mutex<HashMap<String, ()>>,
    fallidos: Mutex<HashMap<String, u64>>,
    avisos: Mutex<()>,
}

// ---- versiones y firmas ----
type Version = ([u64; 3], Option<Vec<String>>);
pub fn version(v: &str) -> Option<Version> {
    let v = v.strip_prefix('v').unwrap_or(v);
    let (n, pre) = v.split_once('-').map_or((v, None), |(a, b)| (a, Some(b)));
    let mut p = n.split('.').map(|x| x.parse().ok());
    let r = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then(|| (r, pre.map(|x| x.split('.').map(String::from).collect())))
}
/// Compara como los números de versión: 0.2.15 va después de 0.2.15-beta.9, y beta.10 después de beta.9.
pub fn comparar(a: &str, b: &str) -> Ordering {
    let (Some(a), Some(b)) = (version(a), version(b)) else { return Ordering::Equal };
    a.0.cmp(&b.0).then_with(|| match (&a.1, &b.1) {
        (None, None) => Ordering::Equal,
        (None, _) => Ordering::Greater,
        (_, None) => Ordering::Less,
        (Some(x), Some(y)) => x.iter().zip(y).map(|(x, y)| match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), _) => Ordering::Less,
            (_, Ok(_)) => Ordering::Greater,
            _ => x.cmp(y),
        }).find(|o| o.is_ne()).unwrap_or(x.len().cmp(&y.len())),
    })
}
fn firma_vale(datos: &[u8], sig: &str, clave: &str) -> bool {
    let v = || {
        let k: [u8; 32] = B64.decode(clave).ok()?.try_into().ok()?;
        let s: [u8; 64] = B64.decode(sig.trim()).ok()?.try_into().ok()?;
        ed25519_dalek::VerifyingKey::from_bytes(&k).ok()?.verify_strict(datos, &ed25519_dalek::Signature::from_bytes(&s)).ok()
    };
    v().is_some()
}
fn es_sha256(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}
fn escribir(f: &Path, b: &[u8]) -> Result<()> {
    // entero y de una vez: el juego lo puede leer en cualquier momento
    let t = datos::con_sufijo(f, ".tmp");
    std::fs::write(&t, b)?;
    datos::mover(&t, f)
}

// ---- menu.json ----
fn nombre_hud(v: &str) -> String {
    v.chars().filter(|c| !c.is_control() && !"\"\\".contains(*c)).collect::<String>().trim().chars().take(24).collect()
}
fn elementos(h: &Value) -> Value {
    let mut o = Map::new();
    for k in HUD {
        let e = &h[k];
        if !e.is_object() {
            continue;
        }
        let mut q = Map::new();
        if e["on"].is_boolean() {
            q.insert("on".into(), e["on"].clone());
        }
        for (k, a, b) in [("x", 0.0, 1.0), ("y", 0.0, 1.0), ("s", 0.5, 3.0)] {
            if let Some(n) = e[k].as_f64() {
                q.insert(k.into(), json!(if k == "s" { (n.clamp(a, b) * 100.0).round() / 100.0 } else { n.clamp(a, b) }));
            }
        }
        o.insert(k.into(), Value::Object(q));
    }
    Value::Object(o)
}
/// Solo los campos conocidos y con valores que el mod entiende.
fn menu_limpio(i: &Value) -> Value {
    let mut o = json!({});
    let propio = |s: &str| s.strip_prefix("f:").is_some_and(|f| !f.is_empty() && f.chars().count() <= 120 && !f.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']));
    if let Some(b) = i["bg"].as_str().filter(|b| REMOTOS.iter().any(|r| r.0 == *b) || propio(b)) {
        o["bg"] = json!(b);
    }
    if let Some(a) = i["accent"].as_i64().filter(|a| ACENTOS.contains(&(*a as u32))) {
        o["accent"] = json!(a as u32 as i32);
    }
    let mut copiar = |ruta: &[&str]| {
        let v = ruta.iter().fold(i, |v, k| &v[*k]);
        if v.is_boolean() {
            let mut d = &mut o;
            for k in ruta {
                d = &mut d[*k];
            }
            *d = v.clone();
        }
    };
    for k in ["showNova", "showCape", "toasts"] {
        copiar(&[k]);
    }
    for k in ["time", "copy", "search", "mention"] {
        copiar(&["chat", k]);
    }
    for k in ["freelook", "sprint", "crouch"] {
        copiar(&["move", k, "on"]);
    }
    for k in ["launcher", "contrast", "motion"] {
        copiar(&["acc", k]);
    }
    copiar(&["hud", "zoom", "on"]);
    copiar(&["stream", "on"]);
    if let Some(t) = i["acc"]["text"].as_f64() {
        o["acc"]["text"] = json!(t.clamp(80.0, 150.0).round() as u32);
    }
    if [30, 60, 90, 120, 144].iter().any(|g| i["fps"]["goal"] == *g) {
        o["fps"]["goal"] = i["fps"]["goal"].clone();
    }
    for (k, v) in elementos(&i["hud"]).as_object().into_iter().flatten() {
        o["hud"][k] = v.clone();
    }
    if let Some(p) = i["hudProfile"].as_str() {
        o["hudProfile"] = json!(Some(nombre_hud(p)).filter(|x| !x.is_empty()).unwrap_or("default".into()));
    }
    o
}
/// Conjuntos que se mandan enteros: así se puede renombrar o borrar un perfil del HUD o una regla.
fn menu_conjuntos(s: &Value) -> Map<String, Value> {
    let mut o = Map::new();
    if let Some(p) = s["hudProfiles"].as_object() {
        let m: Map<_, _> = p.iter().take(40).map(|(n, v)| (nombre_hud(n), elementos(v))).filter(|x| !x.0.is_empty()).collect();
        o.insert("hudProfiles".into(), Value::Object(m));
    }
    if let Some(p) = s["hudRules"].as_object() {
        let m: Map<_, _> = p.iter().take(80).map(|(n, v)| {
            let n: String = n.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_lowercase().chars().take(120).collect();
            (n, json!(nombre_hud(v.as_str().unwrap_or(""))))
        }).filter(|x| !x.0.is_empty() && x.1 != "").collect();
        o.insert("hudRules".into(), Value::Object(m));
    }
    o
}
fn mezclar(a: &mut Value, b: Value) {
    match b {
        Value::Object(b) => {
            if !a.is_object() {
                *a = json!({});
            }
            for (k, v) in b {
                mezclar(&mut a[k], v);
            }
        }
        b => *a = b,
    }
}

impl Core {
    pub fn dir_nova(&self) -> PathBuf {
        let d = self.root.join("nova");
        let _ = std::fs::create_dir_all(&d);
        d
    }
    /// Aviso dentro de la partida (el mod lee el archivo cada 2 s).
    pub fn aviso_juego(&self, tipo: &str, texto: &str) {
        if !self.alguna_abierta() || self.apagado("toasts") {
            return;
        }
        let _g = candado(&self.nova.avisos);
        let f = self.dir_nova().join("avisos.json");
        let mut l = datos::leer_json(&f).and_then(|v| v.as_array().cloned()).unwrap_or_default();
        l.push(json!({"id": self.id_nuevo(), "texto": texto.chars().take(120).collect::<String>(), "tipo": tipo, "hora": datos::ahora_ms()}));
        let _ = escribir(&f, json!(l[l.len().saturating_sub(20)..]).to_string().as_bytes());
    }

    // ---- archivos firmados ----
    /// Con la copia al día no se pide nada; si no, se baja con su firma. Si falla vale la copia anterior, que se vuelve a comprobar.
    pub fn firmado(&self, nombre: &str, url: &dyn Fn() -> Result<String>, dura: u64, reintento: u64, clave: &str) -> Option<Value> {
        let f = self.dir_nova().join(format!("cache-{nombre}.json"));
        let c = datos::leer_json(&f).filter(|c| c["key"] == clave);
        let viejo = c.as_ref().and_then(|c| {
            let t = c["text"].as_str()?;
            firma_vale(t.as_bytes(), c["sig"].as_str()?, CLAVE).then(|| serde_json::from_str::<Value>(t).ok())?
        });
        let ahora = datos::ahora_ms();
        if let (Some(c), Some(v)) = (&c, &viejo) {
            if ahora.saturating_sub(c["t"].as_u64().unwrap_or(0)) < dura {
                return Some(v.clone());
            }
        }
        let nuevo = || -> Result<Value> {
            let u = url()?;
            let pide = |u: &str| -> Result<String> {
                let r = self.red.http.get(u).timeout(Duration::from_secs(5)).send()?;
                if !r.status().is_success() {
                    return Err(Error::http(r.status().as_u16()));
                }
                Ok(r.text()?)
            };
            let (t, s) = (pide(&u)?, pide(&format!("{u}.sig"))?);
            if !firma_vale(t.as_bytes(), &s, CLAVE) {
                bail!("firma no válida");
            }
            let v = serde_json::from_str(&t)?;
            datos::guardar_json(&f, &json!({"t": ahora, "key": clave, "text": t, "sig": s}))?;
            Ok(v)
        };
        nuevo().ok().or_else(|| {
            if let Some(mut c) = c {
                c["t"] = json!((ahora + reintento).saturating_sub(dura));
                let _ = datos::guardar_json(&f, &c);
            }
            viejo
        })
    }
    /// Interruptores a distancia: lo que los creadores apagan sin sacar una versión nueva.
    pub fn cargar_remota(&self) {
        let v = self.firmado("nova-config", &|| Ok(format!("{REPO}download/recursos/nova-config.json")), HORA, HORA / 6, "").unwrap_or(Value::Null);
        *candado(&self.nova.remota) = Some(v);
        self.host.emitir("cfg:remote", self.remota());
    }
    pub fn apagado(&self, n: &str) -> bool {
        candado(&self.nova.remota).as_ref().is_some_and(|c| c["off"].as_array().is_some_and(|l| l.iter().any(|x| x == n)))
    }
    pub fn remota(&self) -> Value {
        let c = candado(&self.nova.remota).clone().unwrap_or(Value::Null);
        let off: Vec<&str> = c["off"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|x| x.len() <= 24 && x.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).take(40).collect();
        let a = &c["aviso"];
        let hoy = { let h = sistema::hora(); format!("{}-{:02}-{:02}", h.0, h.1, h.2) };
        let vale = a["id"].as_str().is_some_and(|x| !x.is_empty()) && a["texto"].as_str().is_some_and(|x| !x.trim().is_empty()) && a["hasta"].as_str().is_none_or(|h| h.is_empty() || h.get(..10).unwrap_or(h) >= hoy.as_str());
        let corto = |k: &str, n: usize| a[k].as_str().unwrap_or("").chars().take(n).collect::<String>();
        json!({"off": off, "minMod": c["minMod"].as_str().filter(|v| version(v).is_some()).unwrap_or(""), "launcherViejo": c["minLauncher"].as_str().is_some_and(|m| comparar(COMPAT, m).is_lt()),
            "aviso": if vale { json!({"id": corto("id", 40), "texto": corto("texto", 300), "nivel": a["nivel"].as_str().filter(|n| ["info", "aviso", "error"].contains(n)).unwrap_or("info")}) } else { Value::Null }})
    }

    // ---- el mod ----
    /// La lista de la beta 6, con las huellas que van dentro del programa.
    fn lista_fija() -> Value {
        let jars: Map<String, Value> = nova_huellas::MENUS.iter().map(|(mc, h)| (mc.to_string(), json!({"version": COMPAT, "sha256": h, "url": format!("{REPO}download/v{COMPAT}/nova-menu-{mc}.jar")}))).collect();
        json!({"tag": format!("v{COMPAT}"), "notas": nova_huellas::NOTAS, "jars": jars})
    }
    fn lista_mod(&self) -> Option<Value> {
        if self.apagado("modUpdate") {
            return None;
        }
        // una lista descargada solo cuenta si está firmada y es más nueva
        Some(self.lista_firmada().filter(|v| comparar(v["tag"].as_str().unwrap_or("0.0.0"), COMPAT).is_gt()).unwrap_or_else(Self::lista_fija))
    }
    fn lista_firmada(&self) -> Option<Value> {
        let beta = self.cfg()["channel"] == "beta";
        let de = |t: &str| format!("{REPO}download/{t}/nova-menu.json");
        if !beta {
            return self.firmado("nova-menu", &|| Ok(format!("{REPO}latest/download/nova-menu.json")), 6 * HORA, HORA / 6, "estable");
        }
        self.firmado("nova-menu-beta", &|| {
            let l = self.red.json("https://api.github.com/repos/JustMarcoDev/nova-launcher/releases?per_page=50")?;
            let t = l.as_array().into_iter().flatten().filter(|r| r["draft"] != true && r["assets"].as_array().is_some_and(|a| a.iter().any(|x| x["name"] == "nova-menu.json")))
                .filter_map(|r| r["tag_name"].as_str()).filter(|t| version(t).is_some()).max_by(|a, b| comparar(a, b));
            Ok(de(t.unwrap_or(&format!("v{COMPAT}"))))
        }, 6 * HORA, HORA / 6, "beta")
    }
    /// El `.jar` del menú para esta versión, descargado y comprobado. `None`: se juega sin él.
    pub fn mod_para(&self, mc: &str) -> Option<PathBuf> {
        if !VERSIONES.contains(&mc) {
            return None;
        }
        let d = self.dir_nova();
        let f = d.join("mod-updates.json");
        let mut st = datos::leer_json(&f).filter(Value::is_object).unwrap_or(json!({}));
        let sha = |p: &Path| datos::huella_archivo::<sha2::Sha256>(p).unwrap_or_default();
        let nombre = |v: &str| format!("nova-menu-{mc}-{v}.jar");
        let tengo = |st: &Value| st[mc]["version"].as_str().filter(|v| version(v).is_some() && crate::version_ok(v)).map(|v| (v.to_string(), d.join(nombre(v)))).filter(|x| x.1.is_file() && st[mc]["sha256"].as_str() == Some(&sha(&x.1)));
        let m = self.lista_mod().unwrap_or(Value::Null);
        let e = &m["jars"][mc];
        let ok = (|| {
            let (v, u) = (e["version"].as_str()?, e["url"].as_str()?);
            (version(v).is_some() && crate::version_ok(v) && u.starts_with(&format!("{REPO}download/")) && u.ends_with(&format!("/nova-menu-{mc}.jar")) && e["minLauncher"].as_str().is_none_or(|m| comparar(COMPAT, m).is_ge())).then_some(())?;
            Some((v, u, es_sha256(&e["sha256"])?))
        })();
        if let Some((v, u, h)) = ok.filter(|x| tengo(&st).is_none_or(|t| comparar(x.0, &t.0).is_gt())) {
            self.estado(format!("Descargando el menú de Nova para {mc}…"));
            let (dst, tmp) = (d.join(nombre(v)), d.join(format!("{}.dl", nombre(v))));
            let r = self.bajar(u, &tmp, Opc::con(None)).and_then(|_| if sha(&tmp) == h { datos::mover(&tmp, &dst) } else { Err(Error::new("la huella no coincide")) });
            match r {
                Ok(()) => {
                    if let Some(x) = tengo(&st).filter(|x| x.1 != dst) {
                        let _ = std::fs::remove_file(x.1);
                    }
                    st[mc] = json!({"version": v, "sha256": h, "file": dst.to_string_lossy(), "notas": m["notas"].as_str().unwrap_or("").chars().take(900).collect::<String>()});
                    let _ = datos::guardar_json(&f, &st);
                    self.log(format!("Nova: menú de Nova {v} descargado y comprobado.\n"));
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    self.log(format!("Nova: no se pudo descargar el menú ({}).\n", e.msg));
                }
            }
        }
        // se vuelve a comprobar cada vez: nunca se carga un .jar que haya cambiado
        if let Some((v, p)) = tengo(&st) {
            if st[mc]["sha256"].as_str() == Some(&sha(&p)) {
                let n = st[mc]["notas"].as_str().unwrap_or("").trim();
                let nw = d.join("news.txt");
                let _ = if n.is_empty() { std::fs::remove_file(nw) } else { std::fs::write(nw, format!("ver:{v}\n{n}\n")) };
                return Some(p);
            }
            let _ = std::fs::remove_file(p);
            st.as_object_mut().expect("es un objeto").remove(mc);
            let _ = datos::guardar_json(&f, &st);
        }
        self.log(format!("Nova: no se pudo preparar el menú de Nova para {mc} (sin conexión y sin copia en el disco).\n"));
        None
    }
    /// Restos de descargas cortadas y jars del menú que ya no usa nadie.
    pub fn ordenar_nova(&self) {
        let d = self.dir_nova();
        let st = datos::leer_json(&d.join("mod-updates.json")).unwrap_or(Value::Null);
        let usados: Vec<String> = st.as_object().into_iter().flatten().filter_map(|(mc, x)| Some(format!("nova-menu-{mc}-{}.jar", x["version"].as_str()?))).collect();
        for n in datos::nombres(&d) {
            let p = d.join(&n);
            let viejo = datos::ahora_ms().saturating_sub(datos::mtime_ms(&p)) > HORA;
            if p.is_file() && ((viejo && [".dl", ".tmp", ".part"].iter().any(|x| n.ends_with(x))) || (n.starts_with("nova-menu-") && n.ends_with(".jar") && !usados.contains(&n))) {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    // ---- lo que el juego lee ----
    /// Prepara los archivos que lee el mod y devuelve sus argumentos de Java.
    pub fn preparar_nova(self: &Arc<Self>, jar: &Path, mc: &str, ld: &str, act: &Value, clave: &str, extra: &[String]) -> Vec<String> {
        let d = self.dir_nova();
        let cfg = self.cfg();
        let _ = std::fs::remove_file(d.join("estado.json"));
        let _ = escribir(&d.join("avisos.json"), b"[]");
        let fav: Vec<Value> = self.mis_servidores().into_iter().map(|(n, h, p)| json!({"name": n, "host": h, "port": p})).collect();
        let _ = escribir(&d.join("servers.json"), json!({"fav": fav}).to_string().as_bytes());
        self.menu_de_este_perfil();
        self.accesibilidad_al_menu(&cfg);
        self.escribir_cuentas();
        self.escribir_logros();
        let skin = self.skin_para(act);
        if !d.join(REMOTOS[0].1).is_file() {
            self.estado("Descargando el fondo del menú de Nova…");
            let _ = self.pedir_fondo("hole");
        }
        let c = self.clone();
        std::thread::spawn(move || while c.alguna_abierta() || c.abriendo() {
            c.convertir_fondos();
            std::thread::sleep(Duration::from_millis(2500));
        });
        let ruta = |f: &str| d.join(f).to_string_lossy().into_owned();
        let ms = act["type"] == "microsoft";
        let bajo = cfg["lowRam"].as_bool().unwrap_or(sistema::ram_total_gb() <= 8);
        let off: Vec<String> = self.remota()["off"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).collect();
        let mut o = vec![
            format!("-Dnova.off={}", off.join(",")), format!("-Dnova.key={clave}"), format!("-Dnova.dir={}", d.to_string_lossy()), format!("-Dnova.skin={}", skin.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()),
            format!("-Dnova.premium={}", u8::from(ms)), "-Dnova.presence=".into(), format!("-Dnova.user={}", act["name"].as_str().unwrap_or("")), format!("-Dnova.bg={}", if d.join(REMOTOS[0].1).is_file() { ruta(REMOTOS[0].1) } else { String::new() }),
            format!("-Dnova.bg2={}", ruta(REMOTOS[1].1)), format!("-Dnova.bg3={}", ruta(REMOTOS[2].1)), format!("-Dnova.lowpower={bajo}"), format!("-Dfabric.addMods={}", jar.to_string_lossy()), format!("-Dnova.version={COMPAT}"),
            format!("-Dnova.mc={mc}"), format!("-Dnova.loader={}", if ld == "Fabric" { "Fabric" } else { "Nova" }),
        ];
        if self.con_bateria(&cfg) {
            o.push("-Dnova.battery=true".into());
        }
        if self.clips_activos() {
            o.push("-Dnova.clips=true".into());
        }
        if d.join("news.txt").is_file() {
            o.push(format!("-Dnova.news={}", ruta("news.txt")));
        }
        o.extend(extra.iter().filter(|x| x.starts_with("-Dnova.") && x[7..].split_once('=').is_some_and(|(a, b)| !a.is_empty() && a.chars().chain(b.chars()).all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)))).cloned());
        o
    }
    fn con_bateria(&self, cfg: &Value) -> bool {
        match cfg["battery"].as_str() {
            Some("always") => true,
            Some("never") => false,
            _ => sistema::en_bateria(),
        }
    }
    /// Cuentas para «Cambiar de usuario» dentro del juego: nunca la sesión.
    pub fn escribir_cuentas(&self) {
        let (l, act) = cuentas::estado(&self.cfg());
        let l: Vec<Value> = l.iter().map(|a| {
            let n = a["name"].as_str().unwrap_or("");
            let p = self.skin_elegida(a["id"].as_str().unwrap_or("")).or_else(|| Some(self.skin_guardada(n)).filter(|p| a["type"] == "microsoft" && p.is_file()));
            json!({"id": a["id"], "name": n, "type": if a["type"] == "microsoft" { "microsoft" } else { "offline" }, "skin": p.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()})
        }).collect();
        let _ = escribir(&self.dir_nova().join("accounts.json"), json!({"active": act["id"], "accounts": l}).to_string().as_bytes());
    }

    // ---- menú de Nova desde Ajustes ----
    fn f_menu(&self) -> PathBuf {
        self.dir_nova().join("menu.json")
    }
    pub fn menu(&self) -> Value {
        self.menu_de_este_perfil();
        datos::leer_json(&self.f_menu()).filter(Value::is_object).unwrap_or(json!({}))
    }
    pub fn poner_menu(&self, p: &Value) -> Result<Value> {
        let mut m = self.menu();
        mezclar(&mut m, menu_limpio(p));
        for (k, v) in menu_conjuntos(&p["_set"]) {
            m[k] = v;
        }
        // el HUD de arriba es siempre el del perfil «default»: el mod vuelve a él al salir de una partida
        if m["hudProfiles"]["default"].as_object().is_some_and(|d| !d.is_empty()) {
            let d = m["hudProfiles"]["default"].clone();
            mezclar(&mut m["hud"], d);
            m["hudProfile"] = json!("default");
        }
        escribir(&self.f_menu(), m.to_string().as_bytes())?;
        self.guardar_menu();
        Ok(m)
    }
    pub fn ver_menu(&self) -> Value {
        json!({"cfg": self.menu(), "bgs": self.fondos(), "accents": ACENTOS.map(|a| format!("#{:06x}", a & 0xffffff)), "accentVals": ACENTOS.map(|a| a as i32), "versions": VERSIONES})
    }
    /// `nova/menu.json` es de un perfil cada vez: al cambiar se guarda el del anterior y se pone el de este.
    fn menu_de_este_perfil(&self) {
        let f = self.dir_nova().join("dueno-menu.json");
        let d = datos::leer_json(&f).unwrap_or(Value::Null);
        if d["id"] == *self.perfil {
            return;
        }
        let de = |id: &str| crate::perfiles::carpeta(&self.root, id).join("menu.json");
        if let Some(a) = d["id"].as_str().filter(|a| crate::perfiles::cargar(&self.root).list.iter().any(|p| p.id == *a)) {
            let _ = std::fs::copy(self.f_menu(), de(a));
        }
        if d["id"].is_string() {
            let _ = std::fs::remove_file(self.f_menu());
        }
        if let Ok(b) = std::fs::read(de(&self.perfil)) {
            let _ = escribir(&self.f_menu(), &b);
        }
        let _ = datos::guardar_json(&f, &json!({"id": self.perfil}));
    }
    pub fn guardar_menu(&self) {
        let _ = std::fs::copy(self.f_menu(), self.pdir.join("menu.json"));
    }
    fn accesibilidad_al_menu(&self, cfg: &Value) {
        let mut m = self.menu();
        if m["acc"]["launcher"] == true {
            m["acc"] = json!({"launcher": true, "text": 100, "contrast": cfg["contrast"] == true, "motion": cfg["rmotion"] == true});
            let _ = escribir(&self.f_menu(), m.to_string().as_bytes());
        }
    }

    // ---- fondos ----
    pub fn dir_fondos(&self) -> PathBuf {
        let d = self.dir_nova().join("fondos");
        let _ = std::fs::create_dir_all(&d);
        d
    }
    fn estado_fondo(&self, f: &str, v: Option<Value>) {
        let _g = candado(&self.nova.avisos);
        let p = self.dir_nova().join("fondos-estado.json");
        let mut o = datos::leer_json(&p).filter(Value::is_object).unwrap_or(json!({}));
        match v {
            Some(v) => o[f] = v,
            None => drop(o.as_object_mut().and_then(|o| o.remove(f))),
        }
        let _ = escribir(&p, o.to_string().as_bytes());
    }
    pub fn fondos(&self) -> Value {
        let nombres = datos::leer_json(&self.dir_nova().join("nombres.json")).unwrap_or(Value::Null);
        let mut l: Vec<Value> = REMOTOS.iter().map(|r| json!({"id": r.0, "name": r.2})).collect();
        let mut n: Vec<String> = datos::nombres(&self.dir_fondos()).into_iter().filter(|f| nvb::es_medio(f)).collect();
        n.sort_by_key(|f| f.to_lowercase());
        l.extend(n.iter().map(|f| json!({"id": format!("f:{f}"), "name": nombres[f].as_str().unwrap_or(f.rsplit_once('.').map_or(f, |x| x.0))})));
        json!(l)
    }
    /// Fondo del menú para pintarlo también en el launcher: la imagen, o el vídeo ya convertido. Lo demás se ve como agujero negro.
    pub fn fondo_del_menu(&self) -> Option<PathBuf> {
        let m = self.menu();
        let f = m["bg"].as_str()?.strip_prefix("f:")?;
        let p = datos::segura(&self.dir_fondos(), f).ok()?;
        if nvb::es_imagen(f) {
            return p.is_file().then_some(p);
        }
        let c = self.dir_nova().join("cache");
        [format!("{f}.720.nvb"), format!("{f}.nvb")].into_iter().map(|n| c.join(n)).find(|p| p.is_file())
    }
    /// Descarga uno de los fondos publicados, con su progreso a la vista del juego.
    pub fn pedir_fondo(&self, id: &str) -> Result<()> {
        let Some((_, f, nombre)) = REMOTOS.iter().find(|r| r.0 == id) else { bail!("Fondo desconocido") };
        let dst = self.dir_nova().join(f);
        if dst.is_file() || candado(&self.nova.bajando).insert(f.to_string(), ()).is_some() {
            return Ok(());
        }
        self.estado_fondo(f, Some(json!({"state": "working", "progress": 0})));
        let r = (|| {
            let base = format!("{REPO}download/recursos/");
            let m = self.firmado("fondos", &|| Ok(format!("{base}fondos.json")), 6 * HORA, HORA / 6, "").unwrap_or_else(|| json!({"files": nova_huellas::FONDOS.iter().map(|(n, h, t)| (n.to_string(), json!({"url": format!("{base}{n}"), "sha256": h, "size": t}))).collect::<Map<_, _>>()}));
            let e = &m["files"][*f];
            let (Some(u), Some(h), Some(n)) = (e["url"].as_str().filter(|u| u.starts_with(&base)), es_sha256(&e["sha256"]), e["size"].as_u64().filter(|n| *n > 0)) else { bail!("El fondo no está en la lista de recursos") };
            let tmp = datos::con_sufijo(&dst, ".dl");
            let fin = std::sync::atomic::AtomicBool::new(false);
            let r = std::thread::scope(|s| {
                s.spawn(|| while !fin.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(700));
                    let t = [&tmp, &datos::con_sufijo(&tmp, ".part")].iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).max().unwrap_or(0);
                    if !fin.load(std::sync::atomic::Ordering::Relaxed) {
                        self.estado_fondo(f, Some(json!({"state": "working", "progress": (t as f64 / n as f64).min(0.99)})));
                    }
                });
                let r = self.bajar(u, &tmp, Opc::con(None));
                fin.store(true, std::sync::atomic::Ordering::Relaxed);
                r
            });
            r?;
            if datos::huella_archivo::<sha2::Sha256>(&tmp)? != h {
                let _ = std::fs::remove_file(&tmp);
                bail!("Archivo corrupto: la huella no coincide");
            }
            datos::mover(&tmp, &dst)
        })();
        candado(&self.nova.bajando).remove(*f);
        self.estado_fondo(f, r.as_ref().err().map(|e| json!({"state": "error", "msg": e.msg.chars().take(80).collect::<String>()})));
        if r.is_ok() {
            self.estado(format!("Fondo «{nombre}» descargado"));
        }
        r
    }
    /// Copia fotos o vídeos elegidos a la carpeta de fondos. Con `cambiar`, sustituye uno que ya está.
    pub fn elegir_fondos(&self, cambiar: Option<&str>) -> Result<Vec<String>> {
        let l = self.host.elegir_archivos("Fondo para el menú de Nova", cambiar.is_none(), "Imagen o vídeo", nvb::MEDIOS);
        self.anadir_fondos(&l, cambiar)
    }
    fn anadir_fondos(&self, l: &[PathBuf], cambiar: Option<&str>) -> Result<Vec<String>> {
        let (d, fn_) = (self.dir_fondos(), self.dir_nova().join("nombres.json"));
        let mut o = vec![];
        for p in l {
            let (Some(n), Some(ext)) = (p.file_stem().map(|x| x.to_string_lossy().into_owned()), p.extension().map(|x| x.to_string_lossy().into_owned())) else { continue };
            if !nvb::es_medio(&format!("x.{ext}")) {
                continue;
            }
            let dst = match cambiar.map(datos::nombre_archivo).transpose()? {
                Some(v) => {
                    let n = format!("{}.{ext}", v.rsplit_once('.').map_or(v.as_str(), |x| x.0));
                    if n != v {
                        let _ = std::fs::remove_file(d.join(&v));
                        let mut m = datos::leer_json(&fn_).unwrap_or(json!({}));
                        if let Some(x) = m.as_object_mut().and_then(|m| m.remove(&v)) {
                            m[&n] = x;
                            datos::guardar_json(&fn_, &m)?;
                        }
                    }
                    n
                }
                None => std::iter::once(format!("{n}.{ext}")).chain((2..).map(|k| format!("{n} ({k}).{ext}"))).find(|x| !d.join(x).exists()).unwrap_or_default(),
            };
            std::fs::copy(p, d.join(&dst))?;
            // al copiar se conserva la fecha del original: con la de ahora se sabe que hay que convertirlo
            let _ = std::fs::File::options().write(true).open(d.join(&dst)).and_then(|h| h.set_modified(std::time::SystemTime::now()));
            candado(&self.nova.fallidos).remove(&dst);
            o.push(dst);
        }
        Ok(o)
    }
    /// Convierte lo nuevo de la carpeta de fondos y quita lo que ya no tiene original.
    pub fn convertir_fondos(&self) {
        let Some(_t) = self.turno("fondos") else { return };
        let (d, c) = (self.dir_fondos(), self.dir_nova().join("cache"));
        let _ = std::fs::create_dir_all(&c);
        let l: Vec<String> = datos::nombres(&d).into_iter().filter(|f| nvb::es_medio(f)).collect();
        for n in datos::nombres(&c) {
            if let Some(b) = n.strip_suffix(".nvb") {
                if !l.iter().any(|f| f == b.strip_suffix(".720").unwrap_or(b)) {
                    let _ = std::fs::remove_file(c.join(&n));
                }
            }
        }
        for f in datos::leer_json(&self.dir_nova().join("fondos-estado.json")).unwrap_or(Value::Null).as_object().into_iter().flatten().map(|x| x.0) {
            if !l.contains(f) && !REMOTOS.iter().any(|r| r.1 == f) {
                self.estado_fondo(f, None);
            }
        }
        for f in l {
            let (o, dst) = (d.join(&f), c.join(format!("{f}.nvb")));
            let m = datos::mtime_ms(&o);
            if datos::ahora_ms().saturating_sub(m) < 1500 || datos::mtime_ms(&dst) >= m || candado(&self.nova.fallidos).get(&f) == Some(&m) {
                continue;
            }
            self.estado_fondo(&f, Some(json!({"state": "working", "progress": 0})));
            let bajo = self.cfg()["lowRam"].as_bool().unwrap_or(sistema::ram_total_gb() <= 8);
            match nvb::convertir(&o, &dst, bajo, &|p| self.estado_fondo(&f, Some(json!({"state": "working", "progress": p})))) {
                Ok(()) => self.estado_fondo(&f, None),
                Err(e) => {
                    candado(&self.nova.fallidos).insert(f.clone(), m);
                    self.estado_fondo(&f, Some(json!({"state": "error", "error": e.msg.chars().take(120).collect::<String>()})));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    #[test]
    fn orden_de_versiones() {
        for (a, b) in [("0.2.15-beta.9", "0.2.15-beta.10"), ("0.2.20-beta.6", "0.2.20"), ("v0.2.19", "0.2.20-beta.1"), ("1.0.0", "1.0.1"), ("1.0.0-alfa", "1.0.0-beta")] {
            assert_eq!((comparar(a, b), comparar(b, a)), (Ordering::Less, Ordering::Greater), "{a} {b}");
        }
        assert!(version("1.0").is_none() && version("x").is_none() && version("1.0.0.1").is_none());
    }
    #[test]
    fn firmas() {
        use ed25519_dalek::Signer;
        let k = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
        let (pk, s) = (B64.encode(k.verifying_key().to_bytes()), B64.encode(k.sign(b"hola").to_bytes()));
        assert!(firma_vale(b"hola", &format!("{s}\n"), &pk));
        assert!(!firma_vale(b"hola!", &s, &pk) && !firma_vale(b"hola", "", &pk) && !firma_vale(b"hola", &s, CLAVE));
    }
    #[test]
    fn menu() {
        let (_d, c) = core();
        std::fs::write(c.f_menu(), r#"{"teclas":{"zoom":67},"bg":"earth","hud":{"fps":{"on":false,"x":0.2}}}"#).unwrap();
        let m = c.poner_menu(&json!({"bg": "f:../x.png", "accent": ACENTOS[2] as i32, "malo": 1, "hud": {"fps": {"on": true, "s": 9}}, "acc": {"text": 500}, "fps": {"goal": 61}})).unwrap();
        assert_eq!((&m["bg"], &m["teclas"]["zoom"], &m["accent"]), (&json!("earth"), &json!(67), &json!(ACENTOS[2] as i32)));
        assert_eq!(m["hud"]["fps"], json!({"on": true, "x": 0.2, "s": 3.0}));
        assert_eq!((&m["acc"]["text"], &m["malo"], &m["fps"]), (&json!(150), &Value::Null, &Value::Null));
        let m = c.poner_menu(&json!({"_set": {"hudProfiles": {"default": {"fps": {"on": false}}, "PvP": {}}, "hudRules": {" MC.Hypixel.net ": "PvP"}}})).unwrap();
        assert_eq!((&m["hud"]["fps"]["on"], &m["hudRules"]["mc.hypixel.net"]), (&json!(false), &json!("PvP")));
        let m = c.poner_menu(&json!({"_set": {"hudProfiles": {"default": {}}}})).unwrap();
        assert!(m["hudProfiles"].get("PvP").is_none());
        assert!(c.pdir.join("menu.json").is_file());
    }
    #[test]
    fn fondos_propios() {
        let (d, c) = core();
        let f = d.path().join("Mi foto.png");
        image::RgbImage::from_pixel(64, 32, image::Rgb([200, 30, 30])).save(&f).unwrap();
        assert_eq!(c.anadir_fondos(&[f.clone(), d.path().join("x.exe")], None).unwrap(), ["Mi foto.png"]);
        assert_eq!(c.anadir_fondos(&[f], None).unwrap(), ["Mi foto (2).png"]);
        c.poner_menu(&json!({"bg": "f:Mi foto.png"})).unwrap();
        assert!(c.fondo_del_menu().unwrap().ends_with("Mi foto.png"));
        std::thread::sleep(Duration::from_millis(1600));
        c.convertir_fondos();
        let b = std::fs::read(c.dir_nova().join("cache/Mi foto.png.nvb")).unwrap();
        assert_eq!((&b[..4], b[4], u16::from_le_bytes([b[10], b[11]])), (&b"NVB1"[..], 1, if sistema::ram_total_gb() <= 8 { 1280 } else { 1920 }));
        std::fs::remove_file(c.dir_fondos().join("Mi foto.png")).unwrap();
        c.convertir_fondos();
        assert!(!c.dir_nova().join("cache/Mi foto.png.nvb").exists());
    }
    #[test]
    #[ignore = "usa la red"]
    fn mod_publicado() {
        let (_d, c) = core();
        let p = c.mod_para("1.21.1").expect("el menú se descarga y su firma vale");
        assert!(p.metadata().unwrap().len() > 100_000);
        assert!(c.mod_para("1.12.2").is_none());
        std::fs::write(&p, "cambiado").unwrap();
        assert!(std::fs::read(c.mod_para("1.21.1").unwrap()).unwrap().starts_with(b"PK"), "un jar cambiado se vuelve a bajar");
    }
}
