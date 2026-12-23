//! Informes de error en `errores/`: se guardan en el PC y nunca se envían solos.
use crate::bail;
use crate::error::{Error, Result};
use crate::{datos, Core};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const MAX: usize = 40;

impl Core {
    pub fn dir_errores(&self) -> PathBuf {
        self.root.join("errores")
    }
    /// Guarda un informe y devuelve su ruta (vacía si no se pudo).
    pub fn informe(&self, tipo: &str, e: &Error, paso: &str, info: &[(&str, &str)]) -> String {
        let d = self.dir_errores();
        if std::fs::create_dir_all(&d).is_err() {
            return String::new();
        }
        let tipo: String = tipo.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(30).collect();
        let f = d.join(format!("{}_{tipo}.txt", self.id_nuevo()));
        let mut l = vec![
            "Nova Launcher Rust · informe de error".to_string(),
            "=".repeat(40),
            format!("Versión del launcher: {}", env!("CARGO_PKG_VERSION")),
            format!("Sistema: {} {}", std::env::consts::OS, std::env::consts::ARCH),
            format!("Tipo: {tipo}"),
            String::new(),
        ];
        if !paso.is_empty() {
            l.push(format!("Paso en el que falló: {paso}"));
        }
        l.extend(info.iter().filter(|x| !x.1.is_empty()).map(|(k, v)| format!("{k}: {v}")));
        l.push(format!("\nCausa: {}\n\nSi pides ayuda, envía este archivo tal cual.", e.msg));
        let txt = sin_usuario(&l.join("\n"));
        if std::fs::write(&f, txt).is_err() {
            return String::new();
        }
        let mut v: Vec<String> = datos::nombres(&d).into_iter().filter(|n| n.ends_with(".txt")).collect();
        v.sort();
        for n in v.iter().take(v.len().saturating_sub(MAX)) {
            let _ = std::fs::remove_file(d.join(n));
        }
        f.to_string_lossy().into_owned()
    }
    /// El mismo error con la ruta del informe al final, como la espera la interfaz. Una cancelación no es un error.
    pub fn con_informe(&self, tipo: &str, e: Error, paso: &str, info: &[(&str, &str)]) -> Error {
        if e.cancelado {
            return e;
        }
        let f = self.informe(tipo, &e, paso, info);
        if f.is_empty() { e } else { Error { msg: format!("{} ‹informe: {f}›", e.msg), ..e } }
    }
    pub fn leer_informe(&self, f: &str) -> Result<String> {
        let p = self.dentro(Path::new(f), &self.dir_errores())?;
        Ok(std::fs::read_to_string(p)?.chars().take(6000).collect())
    }
    /// Comprueba que un archivo que nombra la interfaz existe y está dentro de `base`.
    pub fn dentro(&self, p: &Path, base: &Path) -> Result<PathBuf> {
        match (p.canonicalize(), base.canonicalize()) {
            (Ok(a), Ok(b)) if a.starts_with(&b) && a.is_file() => Ok(a),
            _ => bail!("Archivo no válido"),
        }
    }
}

/// Quita el nombre de usuario de Windows de las rutas: estos informes se suelen pegar en sitios públicos.
pub fn sin_usuario(t: &str) -> String {
    let re = regex::Regex::new(r#"(?i)([a-z]:[\\/]+users[\\/]+)[^\\/\s"'<>|:]+"#).expect("expresión fija");
    re.replace_all(t, "$1[usuario]").into_owned()
}

pub fn ayuda() -> Value {
    serde_json::from_str(include_str!("ayuda.json")).unwrap_or_else(|_| json!({"items": []}))
}
/// Entrada de la ayuda que explica cada causa detectada.
pub fn ayuda_de(causa: &str) -> &'static str {
    match causa {
        "ram" => "ram",
        "java" => "java",
        "mods" => "mod",
        "auth" => "cuenta",
        "gpu" => "gpu",
        "native" | "unknown" => "cierra",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::core;
    #[test]
    fn informes() {
        let (d, c) = core();
        let e = c.con_informe("mod", Error::new("falló en C:\\Users\\pepito\\x"), "descargar", &[("Instancia", "a"), ("Nada", "")]);
        let f = e.msg.split("informe: ").nth(1).unwrap().trim_end_matches('›').to_string();
        let t = c.leer_informe(&f).unwrap();
        assert!(t.contains("Instancia: a") && !t.contains("Nada") && !t.contains("pepito"), "{t}");
        let fuera = d.path().join("fuera.txt");
        std::fs::write(&fuera, "x").unwrap();
        assert!(c.leer_informe(fuera.to_str().unwrap()).is_err());
        assert!(c.leer_informe(&format!("{}/../../fuera.txt", c.dir_errores().display())).is_err());
        assert!(!c.con_informe("m", Error::cancelado(), "", &[]).msg.contains("informe"));
    }
    #[test]
    fn la_ayuda_tiene_todas_las_causas() {
        let a = ayuda();
        for x in ["ram", "java", "mods", "auth", "gpu", "native", "unknown"] {
            assert!(a["items"].as_array().unwrap().iter().any(|i| i["id"] == ayuda_de(x)), "{x}");
        }
    }
}
