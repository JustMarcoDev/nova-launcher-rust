//! Perfiles por persona en el mismo PC. Cada uno tiene su carpeta (cuentas, tema, ajustes, favoritas);
//! las instancias y las versiones descargadas son de todos. El PIN es una puerta del launcher: no cifra el disco.
use crate::bail;
use crate::datos::{ahora_ms, borrar as borrar_ruta, guardar_json, hex, leer_json, slug};
use crate::error::{Error, Result};
use crate::sistema;
use base64::{prelude::BASE64_STANDARD as B64, Engine};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const PRINCIPAL: &str = "principal";
pub const COLORES: [&str; 8] = ["#2ee06f", "#4fa8ff", "#ff9f2e", "#a78bfa", "#f472b6", "#22d3ee", "#f5c542", "#ef4444"];
const MAX: usize = 12;

#[derive(Debug, Clone)]
pub struct Perfil {
    pub id: String,
    pub nombre: String,
    pub color: String,
    pub pin: Option<String>,
}
#[derive(Debug, Clone)]
pub struct Lista {
    pub list: Vec<Perfil>,
    pub last: String,
}

fn archivo(root: &Path) -> PathBuf {
    root.join("perfiles.json")
}
fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
pub fn carpeta(root: &Path, id: &str) -> PathBuf {
    root.join("perfiles").join(id)
}
fn nombre_ok(n: &str) -> Option<String> {
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let l = n.chars().count();
    ((1..=20).contains(&l) && !n.chars().any(|c| c.is_control() || c == '<' || c == '>')).then_some(n)
}

pub fn cargar(root: &Path) -> Lista {
    let o = leer_json(&archivo(root)).unwrap_or(Value::Null);
    let mut list: Vec<Perfil> = vec![];
    for p in o["list"].as_array().into_iter().flatten() {
        let id = p["id"].as_str().unwrap_or("");
        if !id_ok(id) || list.iter().any(|x| x.id == id) {
            continue;
        }
        let color = p["color"].as_str().filter(|c| COLORES.contains(c)).unwrap_or(COLORES[list.len() % COLORES.len()]);
        list.push(Perfil {
            id: id.into(),
            nombre: p["name"].as_str().and_then(nombre_ok).unwrap_or_else(|| id.into()),
            color: color.into(),
            pin: p["pin"].as_str().filter(|x| !x.is_empty()).map(Into::into),
        });
    }
    if list.is_empty() {
        list.push(Perfil { id: PRINCIPAL.into(), nombre: "Principal".into(), color: COLORES[0].into(), pin: None });
    }
    let last = o["last"].as_str().filter(|l| list.iter().any(|p| p.id == *l)).unwrap_or(&list[0].id).to_string();
    Lista { list, last }
}
pub fn guardar(root: &Path, l: &Lista) -> Result<()> {
    let list: Vec<Value> = l
        .list
        .iter()
        .map(|p| {
            let mut m = json!({"id": p.id, "name": p.nombre, "color": p.color});
            if let Some(x) = &p.pin {
                m["pin"] = json!(x);
            }
            m
        })
        .collect();
    guardar_json(&archivo(root), &json!({"v": 1, "list": list, "last": l.last}))
}

pub struct Arranque {
    pub id: String,
    /// Hay que pasar por el selector: varios perfiles o PIN, y no se viene de un cambio ya confirmado.
    pub bloqueado: bool,
}
/// Elige el perfil de este arranque: el pedido con `--perfil=<id>` o el último usado.
pub fn arrancar(root: &Path, args: &[String]) -> Result<Arranque> {
    std::fs::create_dir_all(root)?;
    let mut l = cargar(root);
    let pedido = args.iter().find_map(|a| a.strip_prefix("--perfil=")).unwrap_or("");
    let id = if l.list.iter().any(|p| p.id == pedido) { pedido.to_string() } else { l.last.clone() };
    let paso = leer_paso(root, &id);
    let bloqueado = !paso && (l.list.len() > 1 || l.list.iter().any(|p| p.id == id && p.pin.is_some()));
    for p in &l.list {
        std::fs::create_dir_all(carpeta(root, &p.id))?;
    }
    if l.last != id || !archivo(root).exists() {
        l.last = id.clone();
        guardar(root, &l)?;
    }
    Ok(Arranque { id, bloqueado })
}

// Cambiar de perfil reinicia el launcher. Este archivo de un solo uso (30 s) evita pedir el PIN dos veces.
fn f_paso(root: &Path) -> PathBuf {
    root.join("perfiles").join(".paso")
}
pub fn escribir_paso(root: &Path, id: &str) -> Result<()> {
    guardar_json(&f_paso(root), &json!({"id": id, "t": ahora_ms()}))
}
fn leer_paso(root: &Path, id: &str) -> bool {
    let o = leer_json(&f_paso(root)).unwrap_or(Value::Null);
    let _ = std::fs::remove_file(f_paso(root));
    let t = o["t"].as_u64().unwrap_or(0);
    let n = ahora_ms();
    o["id"] == id && n >= t && n - t < 30_000
}

fn pin_ok(p: &str) -> bool {
    p.len() == 4 && p.bytes().all(|b| b.is_ascii_digit())
}
fn derivar(pin: &str, sal: &[u8]) -> [u8; 32] {
    let mut o = [0u8; 32];
    let p = scrypt::Params::new(14, 8, 1, 32).expect("parámetros fijos válidos");
    scrypt::scrypt(pin.as_bytes(), sal, &p, &mut o).expect("longitud fija válida");
    o
}
fn iguales(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |x, (p, q)| x | (p ^ q)) == 0
}
/// Un PIN de 4 cifras se adivina probando 10 000 veces, así que además del scrypt se cifra con la sesión de Windows si se puede.
fn pin_hacer(pin: &str) -> Result<String> {
    if !pin_ok(pin) {
        bail!("El PIN debe tener 4 cifras");
    }
    if let Some(b) = sistema::cifrar(pin.as_bytes()) {
        return Ok(format!("e:{}", B64.encode(b)));
    }
    let mut sal = [0u8; 16];
    getrandom::fill(&mut sal).map_err(|_| Error::new("No se pudo guardar el PIN"))?;
    Ok(format!("h:{}:{}", hex(&sal), hex(&derivar(pin, &sal))))
}
fn de_hex(s: &str) -> Option<Vec<u8>> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}
pub fn pin_vale(guardado: &str, pin: &str) -> bool {
    if !pin_ok(pin) {
        return false;
    }
    if let Some(e) = guardado.strip_prefix("e:") {
        return B64.decode(e).ok().and_then(|b| sistema::descifrar(&b)).is_some_and(|t| iguales(&t, pin.as_bytes()));
    }
    let mut p = guardado.strip_prefix("h:").unwrap_or("").split(':');
    match (p.next().and_then(de_hex), p.next().and_then(de_hex)) {
        (Some(s), Some(h)) if !h.is_empty() => iguales(&derivar(pin, &s), &h),
        _ => false,
    }
}

/// Ajustes de un perfil nuevo: idioma y tema de quien lo crea y una cuenta sin conexión con su nombre.
fn config_nueva(nombre: &str, base: &Value) -> Value {
    let mut c = Map::new();
    c.insert("setupDone".into(), json!(true));
    for k in ["lang", "theme", "accent", "seenVersion"] {
        if let Some(v) = base.get(k) {
            c.insert(k.into(), v.clone());
        }
    }
    let nick: String = nombre.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(16).collect();
    let u = if nick.len() >= 3 { nick } else { "Jugador".into() };
    c.insert("accounts".into(), json!([{"id": "off1", "type": "offline", "name": u}]));
    c.insert("activeAccount".into(), json!("off1"));
    c.insert("username".into(), json!(u));
    Value::Object(c)
}
pub fn agregar(root: &Path, nombre: &str, color: &str, base: &Value) -> Result<String> {
    let n = nombre_ok(nombre).ok_or_else(|| Error::new("Escribe un nombre de 1 a 20 caracteres"))?;
    let mut l = cargar(root);
    if l.list.len() >= MAX {
        bail!("Hay demasiados perfiles (máximo {MAX})");
    }
    if l.list.iter().any(|p| p.nombre.to_lowercase() == n.to_lowercase()) {
        bail!("Ya hay un perfil con ese nombre");
    }
    let mut b: String = slug(&n).chars().take(20).collect();
    b = b.trim_matches('-').to_string();
    if b.is_empty() {
        b = "perfil".into();
    }
    let (mut id, mut i) = (b.clone(), 2);
    while l.list.iter().any(|p| p.id == id) {
        id = format!("{}-{i}", b.chars().take(17).collect::<String>().trim_end_matches('-'));
        i += 1;
    }
    let color = if COLORES.contains(&color) { color } else { COLORES[l.list.len() % COLORES.len()] };
    guardar_json(&carpeta(root, &id).join("config.json"), &config_nueva(&n, base))?;
    l.list.push(Perfil { id: id.clone(), nombre: n, color: color.into(), pin: None });
    guardar(root, &l)?;
    Ok(id)
}
fn con<R>(root: &Path, id: &str, f: impl FnOnce(&mut Lista, usize) -> Result<R>) -> Result<R> {
    let mut l = cargar(root);
    let i = l.list.iter().position(|p| p.id == id).ok_or_else(|| Error::new("Perfil no encontrado"))?;
    let r = f(&mut l, i)?;
    guardar(root, &l)?;
    Ok(r)
}
pub fn editar(root: &Path, id: &str, nombre: Option<&str>, color: Option<&str>) -> Result<()> {
    con(root, id, |l, i| {
        if let Some(n) = nombre {
            let n = nombre_ok(n).ok_or_else(|| Error::new("Escribe un nombre de 1 a 20 caracteres"))?;
            if l.list.iter().any(|p| p.id != id && p.nombre.to_lowercase() == n.to_lowercase()) {
                bail!("Ya hay un perfil con ese nombre");
            }
            l.list[i].nombre = n;
        }
        if let Some(c) = color.filter(|c| COLORES.contains(c)) {
            l.list[i].color = c.into();
        }
        Ok(())
    })
}
pub fn poner_pin(root: &Path, id: &str, pin: &str) -> Result<()> {
    let nuevo = if pin.is_empty() { None } else { Some(pin_hacer(pin)?) };
    con(root, id, |l, i| {
        l.list[i].pin = nuevo;
        Ok(())
    })
}
pub fn eliminar(root: &Path, id: &str) -> Result<()> {
    con(root, id, |l, i| {
        if l.list.len() <= 1 {
            bail!("Debe quedar al menos un perfil");
        }
        l.list.remove(i);
        if l.last == id {
            l.last = l.list[0].id.clone();
        }
        Ok(())
    })?;
    borrar_ruta(&carpeta(root, id))
}

/// ¿Ve este perfil esta instancia? Son de todos, pero cada perfil puede ocultarlas.
pub fn visible(ins: &Value, perfil: &str, cfg: &Value) -> bool {
    let id = ins["id"].as_str().unwrap_or("");
    if ins["hidden"] == true || cfg["hiddenInst"].as_array().is_some_and(|a| a.iter().any(|x| x == id)) {
        return false;
    }
    !(cfg["hideOthers"] == true && ins["owner"].as_str().is_some_and(|o| !o.is_empty() && o != perfil))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn altas_y_bajas() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        assert_eq!(arrancar(r, &[]).unwrap().id, PRINCIPAL);
        let id = agregar(r, "Lucía", "", &json!({"theme": "negro", "ms": {"token": "x"}})).unwrap();
        assert_eq!(id, "lucia");
        assert!(agregar(r, "LUCÍA", "", &Value::Null).is_err(), "nombre repetido");
        assert!(agregar(r, "", "", &Value::Null).is_err());
        assert!(agregar(r, "<b>", "", &Value::Null).is_err());
        let c = leer_json(&carpeta(r, "lucia").join("config.json")).unwrap();
        assert_eq!(c["theme"], "negro");
        assert!(c.get("ms").is_none(), "nunca se heredan las cuentas");
        let id2 = agregar(r, "Lucia!", "", &Value::Null).unwrap();
        assert_eq!(id2, "lucia-2");
        editar(r, "lucia", Some("Ana"), Some("#ef4444")).unwrap();
        assert!(editar(r, "lucia-2", Some("ana"), None).is_err());
        eliminar(r, "lucia-2").unwrap();
        eliminar(r, "lucia").unwrap();
        assert!(!carpeta(r, "lucia").exists());
        assert!(eliminar(r, PRINCIPAL).is_err(), "siempre queda uno");
        assert!(eliminar(r, "../x").is_err());
    }
    #[test]
    fn pin_y_paso() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        arrancar(r, &[]).unwrap();
        assert!(poner_pin(r, PRINCIPAL, "12a4").is_err());
        poner_pin(r, PRINCIPAL, "1234").unwrap();
        let g = cargar(r).list[0].pin.clone().unwrap();
        assert!(!g.contains("1234"));
        assert!(pin_vale(&g, "1234") && !pin_vale(&g, "4321") && !pin_vale(&g, ""));
        assert!(arrancar(r, &[]).unwrap().bloqueado);
        escribir_paso(r, PRINCIPAL).unwrap();
        assert!(!arrancar(r, &[]).unwrap().bloqueado, "viene de un cambio confirmado");
        assert!(arrancar(r, &[]).unwrap().bloqueado, "el paso vale una sola vez");
        poner_pin(r, PRINCIPAL, "").unwrap();
        assert!(!arrancar(r, &[]).unwrap().bloqueado);
    }
    #[test]
    fn pin_sin_dpapi() {
        let s = [7u8; 16];
        let g = format!("h:{}:{}", hex(&s), hex(&derivar("0420", &s)));
        assert!(pin_vale(&g, "0420") && !pin_vale(&g, "0421") && !pin_vale("h:zz:", "0420"));
    }
    #[test]
    fn quien_ve_que() {
        let i = json!({"id": "a", "owner": "otro"});
        assert!(visible(&i, "yo", &json!({})));
        assert!(!visible(&i, "yo", &json!({"hideOthers": true})));
        assert!(!visible(&i, "otro", &json!({"hiddenInst": ["a"]})));
    }
}
