//! «Optimizar FPS»: qué mods de rendimiento tocan a cada cargador y qué ajustes de options.txt se bajan.
//! Los ajustes solo se bajan, y las claves que no existen no se añaden.
use serde_json::{json, Value};

/// (proyecto de Modrinth, trozo del nombre del archivo para saber si ya está)
type Mod = (&'static str, &'static str);
const FABRIC: &[Mod] = &[("sodium", "sodium"), ("lithium", "lithium"), ("ferrite-core", "ferritecore"), ("immediatelyfast", "immediatelyfast"), ("entityculling", "entityculling"), ("modernfix", "modernfix")];
const FORGE: &[Mod] = &[("embeddium", "embeddium"), ("ferrite-core", "ferritecore"), ("modernfix", "modernfix"), ("entityculling", "entityculling")];
const NEOFORGE: &[Mod] = &[("sodium", "sodium"), ("ferrite-core", "ferritecore"), ("modernfix", "modernfix"), ("entityculling", "entityculling")];

pub fn mods_para(ld: &str, mc: &str) -> Vec<Mod> {
    match ld {
        "Fabric" => FABRIC.to_vec(),
        "Forge" => FORGE.to_vec(),
        // Sodium solo existe para NeoForge desde 1.21
        "NeoForge" if mc == "1.20" || mc.starts_with("1.20.") => FORGE.to_vec(),
        "NeoForge" => NEOFORGE.to_vec(),
        _ => vec![],
    }
}

fn regla(k: &str, v: &str) -> Option<&'static str> {
    let n = v.trim().parse::<f64>().ok();
    let mas = |t: f64, r| n.is_some_and(|x| x > t).then_some(r);
    let es = |w: &str, r| (v.trim() == w).then_some(r);
    match k {
        "renderDistance" => mas(12.0, "12"),
        "simulationDistance" => mas(8.0, "8"),
        "entityDistanceScaling" => mas(0.75, "0.75"),
        "biomeBlendRadius" => mas(2.0, "2"),
        "graphicsMode" => es("2", "1"),
        "particles" => es("0", "1"),
        "entityShadows" | "enableVsync" => es("true", "false"),
        "renderClouds" => es("true", "fast"),
        // 260 = sin límite
        "maxFps" => n.is_some_and(|x| x < 120.0).then_some("260"),
        _ => None,
    }
}
pub fn ajustar(t: &str) -> (String, Vec<Value>) {
    let nl = if t.contains("\r\n") { "\r\n" } else { "\n" };
    let mut c = vec![];
    let l: Vec<String> = t.split('\n').map(|l| l.trim_end_matches('\r')).map(|l| match l.split_once(':').and_then(|(k, v)| regla(k, v).map(|n| (k, v, n))) {
        Some((k, v, n)) => {
            c.push(json!({"key": k, "from": v.trim(), "to": n}));
            format!("{k}:{n}")
        }
        None => l.into(),
    }).collect();
    (l.join(nl), c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solo_baja() {
        let (t, c) = ajustar("version:1\r\nrenderDistance:32\r\nsimulationDistance:5\r\nmaxFps:60\r\nlang:es_es\r\n");
        assert_eq!(t, "version:1\r\nrenderDistance:12\r\nsimulationDistance:5\r\nmaxFps:260\r\nlang:es_es\r\n");
        assert_eq!(c.len(), 2);
        assert!(ajustar(&t).1.is_empty(), "la segunda vez no cambia nada");
    }
    #[test]
    fn mods() {
        assert_eq!(mods_para("NeoForge", "1.20.4")[0].0, "embeddium");
        assert_eq!(mods_para("NeoForge", "1.21.1")[0].0, "sodium");
        assert!(mods_para("Vanilla", "1.21").is_empty());
    }
}
