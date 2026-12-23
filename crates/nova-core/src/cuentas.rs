//! Cuentas de Minecraft (sin conexión y de Microsoft). Las sesiones se guardan cifradas con la clave de Windows
//! y nunca viajan a la interfaz.
use crate::bail;
use crate::datos::ahora_ms;
use crate::error::Result;
use crate::sistema;
use crate::Core;
use base64::{prelude::BASE64_STANDARD as B64, Engine};
use serde_json::{json, Value};

pub fn nombre_ok(n: &str) -> bool {
    (3..=16).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
fn cifrar(t: &str) -> Result<String> {
    match sistema::cifrar(t.as_bytes()) {
        Some(b) => Ok(format!("enc:{}", B64.encode(b))),
        // sin cifrado del sistema no se guarda la sesión en claro
        None => bail!("Windows no ha podido cifrar la sesión, así que no se ha guardado"),
    }
}
pub fn descifrar(t: &str) -> Option<String> {
    let b = B64.decode(t.strip_prefix("enc:")?).ok()?;
    String::from_utf8(sistema::descifrar(&b)?).ok()
}

/// Lista de cuentas y la que está en uso (siempre hay al menos una).
pub fn estado(cfg: &Value) -> (Vec<Value>, Value) {
    let mut a: Vec<Value> = cfg["accounts"].as_array().into_iter().flatten().filter(|x| x["id"].is_string() && x["name"].is_string()).cloned().collect();
    if a.is_empty() {
        a.push(json!({"id": "off1", "type": "offline", "name": cfg["username"].as_str().filter(|n| nombre_ok(n)).unwrap_or("Jugador")}));
    }
    let act = a.iter().find(|x| x["id"] == cfg["activeAccount"]).unwrap_or(&a[0]).clone();
    (a, act)
}
/// Lo que ve la interfaz: sin sesión ni identificador de Microsoft.
pub fn publicas(cfg: &Value) -> Value {
    let (a, act) = estado(cfg);
    let l: Vec<Value> = a.iter().map(|x| json!({"id": x["id"], "type": x["type"], "name": x["name"], "skin": ""})).collect();
    json!({"accounts": l, "active": act["id"]})
}
fn guardar(core: &Core, f: impl FnOnce(&mut Vec<Value>, &mut String) -> Result<()>) -> Result<Value> {
    let c = core.cambiar_cfg(|c| {
        let (mut a, act) = estado(c);
        let mut id = act["id"].as_str().unwrap_or("").to_string();
        f(&mut a, &mut id)?;
        let act = a.iter().find(|x| x["id"] == *id).unwrap_or(&a[0]).clone();
        c["activeAccount"] = act["id"].clone();
        c["username"] = act["name"].clone();
        c["accounts"] = json!(a);
        Ok(())
    })?;
    Ok(publicas(&c))
}
pub fn agregar_offline(core: &Core, nombre: &str) -> Result<Value> {
    let n = nombre.trim();
    if !nombre_ok(n) {
        bail!("El nombre debe tener de 3 a 16 letras, números o _");
    }
    guardar(core, |a, act| {
        if a.iter().any(|x| x["type"] == "offline" && x["name"].as_str().is_some_and(|y| y.eq_ignore_ascii_case(n))) {
            bail!("Ya tienes una cuenta offline con ese nombre");
        }
        *act = format!("o{}", core.id_nuevo());
        a.push(json!({"id": *act, "type": "offline", "name": n}));
        Ok(())
    })
}
pub fn cambiar(core: &Core, id: &str) -> Result<Value> {
    guardar(core, |a, act| {
        if !a.iter().any(|x| x["id"] == id) {
            bail!("Cuenta no encontrada");
        }
        *act = id.into();
        Ok(())
    })
}
pub fn quitar(core: &Core, id: &str) -> Result<Value> {
    guardar(core, |a, _| {
        if a.len() <= 1 {
            bail!("Debe quedar al menos una cuenta");
        }
        a.retain(|x| x["id"] != id);
        Ok(())
    })
}
/// Guarda (o renueva) una cuenta de Microsoft con su permiso de renovación cifrado.
pub fn guardar_microsoft(core: &Core, nombre: &str, uuid: &str, refresh: &str, activar: bool) -> Result<Value> {
    let tok = cifrar(refresh)?;
    guardar(core, |a, act| {
        let id = match a.iter().find(|x| x["type"] == "microsoft" && x["pid"] == uuid) {
            Some(x) => x["id"].as_str().unwrap_or("").to_string(),
            None => format!("m{:x}", ahora_ms()),
        };
        a.retain(|x| x["id"] != *id);
        a.push(json!({"id": id, "type": "microsoft", "name": nombre, "pid": uuid, "token": tok}));
        if activar {
            *act = id;
        }
        Ok(())
    })
}

/// Identificador sin conexión, el mismo que usa Minecraft: UUID v3 de «OfflinePlayer:<nombre>».
pub fn uuid_offline(nombre: &str) -> String {
    use md5::{Digest, Md5};
    let mut h: [u8; 16] = Md5::digest(format!("OfflinePlayer:{nombre}")).into();
    h[6] = (h[6] & 0x0f) | 0x30;
    h[8] = (h[8] & 0x3f) | 0x80;
    crate::datos::hex(&h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;

    #[test]
    fn offline() {
        let (_d, c) = core();
        assert!(agregar_offline(&c, "a b").is_err());
        assert!(agregar_offline(&c, "ab").is_err());
        let r = agregar_offline(&c, "Steve_1").unwrap();
        assert_eq!(r["accounts"].as_array().unwrap().len(), 2);
        assert_eq!(c.cfg()["username"], "Steve_1");
        assert!(agregar_offline(&c, "steve_1").is_err());
        let id = r["active"].as_str().unwrap().to_string();
        let r = quitar(&c, &id).unwrap();
        assert_eq!(r["active"], "off1");
        assert!(quitar(&c, "off1").is_err());
        assert!(cambiar(&c, "nada").is_err());
    }
    #[cfg(windows)]
    #[test]
    fn la_sesion_va_cifrada_y_no_sale() {
        let (_d, c) = core();
        let r = guardar_microsoft(&c, "Alex", "abc", "TOKEN-SECRETO", true).unwrap();
        assert!(!r.to_string().contains("abc") && !r.to_string().contains("token"));
        let disco = std::fs::read_to_string(c.pdir.join("config.json")).unwrap();
        assert!(!disco.contains("TOKEN-SECRETO"));
        let (a, act) = estado(&c.cfg());
        assert_eq!(a.len(), 2);
        assert_eq!(descifrar(act["token"].as_str().unwrap()).unwrap(), "TOKEN-SECRETO");
        guardar_microsoft(&c, "Alex2", "abc", "T2", false).unwrap();
        assert_eq!(estado(&c.cfg()).0.len(), 2, "la misma cuenta no se duplica");
    }
    #[test]
    fn uuid_como_minecraft() {
        assert_eq!(uuid_offline("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
    }
}
