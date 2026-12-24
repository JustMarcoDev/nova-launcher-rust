//! Idiomas. El español es el idioma base: la clave de cada traducción es el texto en español, con `{1}`, `{2}`… en las partes que cambian.
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;

pub const IDIOMAS: [(&str, &str, &str); 8] = [
    ("es", "Español (España)", "Continuar"),
    ("es-419", "Español (Latinoamérica)", "Continuar"),
    ("en", "English (US)", "Continue"),
    ("fr", "Français", "Continuer"),
    ("de", "Deutsch", "Weiter"),
    ("it", "Italiano", "Continua"),
    ("pt-BR", "Português (Brasil)", "Continuar"),
    ("pt", "Português (Portugal)", "Continuar"),
];
// comprimidos por build.rs; solo se descomprime el que se usa
include!(concat!(env!("OUT_DIR"), "/idiomas.rs"));

struct Patron {
    /// Texto fijo entre las partes que cambian.
    fijos: Vec<Box<str>>,
    numeros: Vec<u8>,
    valor: Box<str>,
}
#[derive(Default)]
struct Diccionario {
    actual: String,
    exactos: HashMap<Box<str>, Box<str>>,
    patrones: Vec<Patron>,
    /// Lo que se ve en pantalla se traduce en cada fotograma: se recuerda el resultado.
    hechos: HashMap<Box<str>, Box<str>>,
}
thread_local!(static D: RefCell<Diccionario> = RefCell::default());

fn partir(k: &str) -> (Vec<Box<str>>, Vec<u8>) {
    let (mut fijos, mut nums, mut resto, mut act) = (vec![], vec![], k, String::new());
    while let Some(i) = resto.find('{') {
        let b = resto.as_bytes();
        if b.get(i + 1).is_some_and(u8::is_ascii_digit) && b.get(i + 2) == Some(&b'}') {
            act.push_str(&resto[..i]);
            fijos.push(std::mem::take(&mut act).into());
            nums.push(b[i + 1] - b'0');
            resto = &resto[i + 3..];
        } else {
            act.push_str(&resto[..=i]);
            resto = &resto[i + 1..];
        }
    }
    act.push_str(resto);
    fijos.push(act.into());
    (fijos, nums)
}
impl Patron {
    fn encajar<'a>(&self, s: &'a str) -> Option<Vec<&'a str>> {
        let (pri, ult) = (self.fijos.first()?, self.fijos.last()?);
        let mut r = s.strip_prefix(&**pri)?;
        let mut v = vec![];
        for f in &self.fijos[1..self.fijos.len() - 1] {
            // cada parte tiene al menos una letra
            let salto = r.chars().next()?.len_utf8();
            let i = salto + r[salto..].find(&**f)?;
            v.push(&r[..i]);
            r = &r[i + f.len()..];
        }
        let x = r.strip_suffix(&**ult)?;
        if x.is_empty() {
            return None;
        }
        v.push(x);
        Some(v)
    }
}
impl Diccionario {
    fn cargar(id: &str) -> Self {
        let mut d = Diccionario { actual: id.into(), ..Default::default() };
        let Some(z) = COMPRIMIDOS.iter().find(|x| x.0 == id) else { return d };
        let mut t = String::new();
        if flate2::read::DeflateDecoder::new(z.1).read_to_string(&mut t).is_err() {
            return d;
        }
        for l in t.split('\u{1}') {
            let Some((k, v)) = l.split_once('\u{2}') else { continue };
            let (fijos, numeros) = partir(k);
            if numeros.is_empty() {
                d.exactos.insert(k.into(), v.into());
            } else {
                d.patrones.push(Patron { fijos, numeros, valor: v.into() });
            }
        }
        // primero los más concretos
        d.patrones.sort_by_key(|p| std::cmp::Reverse(p.fijos.iter().map(|f| f.len()).sum::<usize>()));
        d
    }
    fn traducir(&self, s: &str, hondo: u8) -> Option<String> {
        let c = s.trim();
        if c.is_empty() {
            return None;
        }
        let r = if let Some(v) = self.exactos.get(c) {
            v.to_string()
        } else if hondo > 3 {
            return None;
        } else {
            self.patrones.iter().find_map(|p| {
                let x = p.encajar(c)?;
                let mut v = p.valor.to_string();
                for (n, t) in p.numeros.iter().zip(x) {
                    v = v.replace(&format!("{{{n}}}"), &self.traducir(t, hondo + 1).unwrap_or_else(|| t.into()));
                }
                Some(v)
            })?
        };
        Some(if c.len() == s.len() { r } else { s.replacen(c, &r, 1) })
    }
}

pub fn t(s: &str) -> String {
    D.with(|d| {
        let mut d = d.borrow_mut();
        if d.exactos.is_empty() {
            return s.into();
        }
        if let Some(v) = d.hechos.get(s) {
            return v.to_string();
        }
        let r = d.traducir(s, 0).unwrap_or_else(|| s.into());
        if d.hechos.len() > 1500 {
            d.hechos.clear();
        }
        d.hechos.insert(s.into(), r.as_str().into());
        r
    })
}
/// El de la ventana, para los demás hilos: cada uno tiene su propio diccionario.
static ELEGIDO: std::sync::RwLock<&'static str> = std::sync::RwLock::new("es");
pub fn actual() -> &'static str {
    ELEGIDO.read().map_or("es", |a| *a)
}
/// Traduce desde un hilo que no es el de la ventana.
pub fn t_hilo(s: &str) -> String {
    let id = actual();
    D.with(|d| {
        if d.borrow().actual != id {
            *d.borrow_mut() = Diccionario::cargar(id);
        }
    });
    t(s)
}
pub fn del_sistema() -> &'static str {
    let mut b = [0u16; 85];
    // SAFETY: el búfer tiene el tamaño que se indica (LOCALE_NAME_MAX_LENGTH).
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(b.as_mut_ptr(), b.len() as i32) };
    de_windows(&String::from_utf16_lossy(&b[..(n.max(1) - 1) as usize]))
}
fn de_windows(n: &str) -> &'static str {
    let n = n.to_lowercase();
    match n.get(..2).unwrap_or("") {
        "es" => if n == "es" || n == "es-es" { "es" } else { "es-419" },
        "pt" => if n == "pt-br" { "pt-BR" } else { "pt" },
        b => IDIOMAS.iter().map(|x| x.0).find(|x| *x == b).unwrap_or("es"),
    }
}
/// `auto` o un idioma concreto.
pub fn elegir(v: &str) {
    let id = IDIOMAS.iter().map(|x| x.0).find(|x| *x == v).unwrap_or_else(|| if v == "auto" || v.is_empty() { del_sistema() } else { "es" });
    if let Ok(mut a) = ELEGIDO.write() {
        *a = id;
    }
    D.with(|d| {
        if d.borrow().actual != id {
            *d.borrow_mut() = Diccionario::cargar(id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traduce_textos_y_partes_variables() {
        elegir("en");
        assert_eq!(t("Poner PIN"), "Set PIN");
        assert_eq!(t("Demasiados intentos: espera 5 s"), "Too many attempts: wait 5 s");
        assert_eq!(t("¿Borrar «Casa Azul» con sus mundos y mods? No se puede deshacer."), "Delete “Casa Azul” with its worlds and mods? This can't be undone.");
        assert_eq!(t("texto que no existe"), "texto que no existe");
        elegir("es");
        assert_eq!(t("Poner PIN"), "Poner PIN");
    }
    #[test]
    fn todos_se_descomprimen() {
        for (id, _, _) in &IDIOMAS[1..] {
            assert!(Diccionario::cargar(id).exactos.len() > 100, "{id}");
        }
        assert_eq!((de_windows("es-MX"), de_windows("pt-PT"), de_windows("de-AT"), de_windows("ja-JP")), ("es-419", "pt", "de", "es"));
    }
}
