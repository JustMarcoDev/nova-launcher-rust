//! Órdenes que el mod escribe en el registro del juego: `[NOVA:<clave de esta partida>:ACCIÓN:dato]`.
//! La clave cambia en cada partida y la conoce solo el mod: un mensaje del chat o de otro mod no puede dar órdenes al launcher.

/// `(acción, dato)` si la línea es una orden de esta partida.
pub fn leer<'a>(l: &'a str, clave: &str) -> Option<(&'a str, &'a str)> {
    if clave.len() != 32 || l.len() > 4000 || l.contains("[CHAT]") {
        return None;
    }
    let l = l.trim_end().strip_suffix(']')?;
    let i = l.find("[NOVA:")?;
    let r = l[i + 6..].strip_prefix(clave)?.strip_prefix(':')?;
    let (a, d) = r.split_once(':').unwrap_or((r, ""));
    ((2..=12).contains(&a.len()) && a.bytes().all(|b| b.is_ascii_uppercase())).then_some((a, d))
}
pub fn clave() -> String {
    let mut b = [0u8; 16];
    // sin azar del sistema no hay clave: las órdenes del juego se ignoran
    if getrandom::fill(&mut b).is_err() { String::new() } else { crate::datos::hex(&b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordenes() {
        let k = clave();
        assert_eq!(k.len(), 32);
        assert_eq!(leer(&format!("[12:00:00] [Render thread/INFO]: [NOVA:{k}:SHOTNEW:a [1].png] "), &k), Some(("SHOTNEW", "a [1].png")));
        assert_eq!(leer(&format!("x [NOVA:{k}:BENCH:{{\"avg\":3}}]"), &k), Some(("BENCH", "{\"avg\":3}")));
        assert_eq!(leer(&format!("[NOVA:{k}:SHOW]"), &k), Some(("SHOW", "")));
        for l in [format!("[Render thread/INFO]: [CHAT] <x> [NOVA:{k}:SHOW]"), format!("[NOVA:{}:SHOW]", "0".repeat(32)), format!("[NOVA:{k}:show]"), "[NOVA:x:SHOW]".into(), format!("[NOVA:{k}:SHOW] y")] {
            assert!(leer(&l, &k).is_none(), "{l}");
        }
        assert!(leer("[NOVA::SHOW]", "").is_none());
    }
}
