//! Archivos: guardado seguro de JSON, rutas que no se salen de su carpeta, huellas y copia de carpetas.
use crate::bail;
use crate::error::{Error, Result};
use serde_json::Value;
use sha1::Digest;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn ahora_ms() -> u64 {
    a_ms(SystemTime::now())
}
pub fn a_ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
pub fn mtime_ms(p: &Path) -> u64 {
    fs::metadata(p).and_then(|m| m.modified()).map(a_ms).unwrap_or(0)
}

/// Lee un JSON. Si está estropeado, recupera la copia `.bak`; si no hay nada, `None`.
pub fn leer_json(f: &Path) -> Option<Value> {
    let raw = fs::read(f).ok()?;
    if let Ok(v) = serde_json::from_slice(&raw) {
        return Some(v);
    }
    let v: Value = serde_json::from_slice(&fs::read(con_sufijo(f, ".bak")).ok()?).ok()?;
    let _ = fs::write(f, serde_json::to_vec_pretty(&v).ok()?);
    Some(v)
}

/// Escribe un JSON sin dejarlo nunca a medias: temporal, copia del bueno en `.bak` y renombrado.
pub fn guardar_json(f: &Path, v: &Value) -> Result<()> {
    if let Some(d) = f.parent() {
        fs::create_dir_all(d)?;
    }
    if fs::read(f).ok().is_some_and(|b| serde_json::from_slice::<Value>(&b).is_ok()) {
        let _ = fs::copy(f, con_sufijo(f, ".bak"));
    }
    let tmp = con_sufijo(f, ".tmp");
    let mut h = fs::File::create(&tmp)?;
    h.write_all(&serde_json::to_vec_pretty(v)?)?;
    h.sync_all()?;
    drop(h);
    mover(&tmp, f)
}

/// Renombra insistiendo un poco: en Windows el antivirus o el indexador bloquean a veces un archivo recién escrito.
pub fn mover(a: &Path, b: &Path) -> Result<()> {
    let mut i = 0;
    loop {
        match fs::rename(a, b) {
            Ok(()) => return Ok(()),
            Err(e) if i < 8 && matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ResourceBusy | ErrorKind::DirectoryNotEmpty) || e.raw_os_error() == Some(32) && i < 8 => {
                i += 1;
                std::thread::sleep(Duration::from_millis(100 * i));
            }
            Err(_) if a.is_file() => {
                fs::copy(a, b)?;
                let _ = fs::remove_file(a);
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        }
    }
}

pub fn con_sufijo(p: &Path, s: &str) -> PathBuf {
    let mut o = p.as_os_str().to_owned();
    o.push(s);
    PathBuf::from(o)
}

/// Une una ruta que viene de fuera (un modpack, un zip, un JSON) a una carpeta sin que pueda salirse de ella.
pub fn segura(base: &Path, rel: &str) -> Result<PathBuf> {
    let rel = rel.replace('\\', "/");
    // «:» cubre las unidades (C:) y los flujos ocultos de NTFS (archivo.txt:oculto)
    if rel.is_empty() || rel.contains(':') || rel.contains('\0') || rel.starts_with('/') {
        bail!("Ruta no permitida: {rel}");
    }
    let mut out = base.to_path_buf();
    let mut n = 0;
    for c in Path::new(&rel).components() {
        match c {
            Component::Normal(x) => {
                // Windows ignora los puntos y espacios finales: «.. » acabaría siendo «..»
                let t = x.to_string_lossy();
                if t.trim_end_matches(['.', ' ']).is_empty() {
                    bail!("Ruta no permitida: {rel}");
                }
                out.push(x);
                n += 1;
            }
            Component::CurDir => {}
            _ => bail!("Ruta no permitida: {rel}"),
        }
    }
    if n == 0 {
        bail!("Ruta no permitida: {rel}");
    }
    Ok(out)
}

/// Solo el nombre del archivo, sin carpetas ni caracteres que Windows no admite.
pub fn nombre_archivo(n: &str) -> Result<String> {
    let b = n.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if b.trim_matches(['.', ' ']).is_empty() || b.contains(['<', '>', ':', '"', '|', '?', '*']) || b.chars().any(char::is_control) {
        bail!("Nombre de archivo no válido: {n}");
    }
    Ok(b.to_string())
}

/// Nombre legible apto para archivo (exportar, registros).
pub fn nombre_seguro(n: &str, def: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let s: String = s.trim().chars().take(60).collect();
    if s.trim_matches(['.', ' ']).is_empty() { def.into() } else { s }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Huella {
    Sha1(String),
    Sha256(String),
    Sha512(String),
}

impl Huella {
    /// La más fuerte de las que dé el servidor.
    pub fn de(sha1: Option<&str>, sha512: Option<&str>) -> Option<Huella> {
        let ok = |s: Option<&str>, n: usize| s.map(str::to_lowercase).filter(|x| x.len() == n && x.bytes().all(|b| b.is_ascii_hexdigit()));
        ok(sha512, 128).map(Huella::Sha512).or_else(|| ok(sha1, 40).map(Huella::Sha1))
    }
    /// Lee `hashes: {sha1, sha512}` como lo dan Modrinth y Mojang.
    pub fn de_json(h: &Value) -> Option<Huella> {
        Huella::de(h["sha1"].as_str(), h["sha512"].as_str())
    }
    pub fn coincide(&self, p: &Path) -> Result<bool> {
        Ok(match self {
            Huella::Sha1(w) => huella_archivo::<sha1::Sha1>(p)? == w.to_lowercase(),
            Huella::Sha256(w) => huella_archivo::<sha2::Sha256>(p)? == w.to_lowercase(),
            Huella::Sha512(w) => huella_archivo::<sha2::Sha512>(p)? == w.to_lowercase(),
        })
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
pub fn sha1_hex(b: &[u8]) -> String {
    hex(&sha1::Sha1::digest(b))
}
pub fn huella_archivo<D: Digest>(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = D::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(&h.finalize()));
        }
        h.update(&buf[..n]);
    }
}

/// Copia una carpeta. `quiero` recibe la ruta relativa (con «/») y decide si se copia. No sigue enlaces.
pub fn copiar_carpeta(de: &Path, a: &Path, quiero: &dyn Fn(&str) -> bool) -> Result<()> {
    fn paso(de: &Path, a: &Path, rel: &str, quiero: &dyn Fn(&str) -> bool) -> Result<()> {
        fs::create_dir_all(a)?;
        for e in fs::read_dir(de)? {
            let e = e?;
            let n = e.file_name();
            let r = if rel.is_empty() { n.to_string_lossy().into_owned() } else { format!("{rel}/{}", n.to_string_lossy()) };
            if !quiero(&r) {
                continue;
            }
            let t = e.file_type()?;
            if t.is_dir() {
                paso(&e.path(), &a.join(&n), &r, quiero)?;
            } else if t.is_file() {
                fs::copy(e.path(), a.join(&n))?;
            }
        }
        Ok(())
    }
    paso(de, a, "", quiero)
}

/// Borra una carpeta o un archivo; si no existe, no es un error.
pub fn borrar(p: &Path) -> Result<()> {
    let m = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let r = if m.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) };
    r.map_err(Error::from)
}

/// Todos los archivos de una carpeta: (ruta relativa con «/», ruta, tamaño, fecha).
pub fn recorrer(dir: &Path) -> Vec<(String, PathBuf, u64, u64)> {
    fn paso(d: &Path, rel: &str, out: &mut Vec<(String, PathBuf, u64, u64)>) {
        let Ok(es) = fs::read_dir(d) else { return };
        for e in es.flatten() {
            let Ok(t) = e.file_type() else { continue };
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n } else { format!("{rel}/{n}") };
            if t.is_dir() {
                paso(&e.path(), &r, out);
            } else if t.is_file() {
                if let Ok(m) = e.metadata() {
                    out.push((r, e.path(), m.len(), m.modified().map(a_ms).unwrap_or(0)));
                }
            }
        }
    }
    let mut out = vec![];
    paso(dir, "", &mut out);
    out
}
pub fn tamano(p: &Path) -> u64 {
    if p.is_file() { fs::metadata(p).map(|m| m.len()).unwrap_or(0) } else { recorrer(p).iter().map(|x| x.2).sum() }
}

/// Nombres de lo que hay dentro de una carpeta (vacío si no existe).
pub fn nombres(d: &Path) -> Vec<String> {
    fs::read_dir(d).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
}
pub fn carpetas(d: &Path) -> Vec<String> {
    nombres(d).into_iter().filter(|n| d.join(n).is_dir()).collect()
}

pub fn descomprimir(zip: &Path, dest: &Path) -> Result<()> {
    descomprimir_si(zip, dest, &|_| true)
}
/// Descomprime comprobando cada ruta (un zip preparado no puede escribir fuera de `dest`). Los enlaces se ignoran.
pub fn descomprimir_si(zip: &Path, dest: &Path, quiero: &dyn Fn(&str) -> bool) -> Result<()> {
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(fs::File::open(zip)?))?;
    fs::create_dir_all(dest)?;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let n = e.name().to_string();
        if e.is_symlink() || !quiero(&n) || n.trim_matches(['/', '\\', '.']).is_empty() {
            continue;
        }
        let p = segura(dest, n.trim_end_matches(['/', '\\']))?;
        if e.is_dir() {
            fs::create_dir_all(&p)?;
            continue;
        }
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        std::io::copy(&mut e, &mut fs::File::create(&p)?)?;
    }
    Ok(())
}

/// Comprime una carpeta (ruta relativa → la decide `quiero`). Escribe en un temporal y renombra al acabar.
pub fn comprimir(zip: &Path, dir: &Path, quiero: &dyn Fn(&str) -> bool) -> Result<()> {
    let tmp = con_sufijo(zip, ".tmp");
    let r = (|| -> Result<()> {
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(fs::File::create(&tmp)?));
        let mut n = 0;
        for (rel, p, tam, _) in recorrer(dir) {
            if !quiero(&rel) {
                continue;
            }
            let o = zip::write::SimpleFileOptions::default().large_file(tam > u32::MAX as u64);
            z.start_file(rel, o)?;
            std::io::copy(&mut fs::File::open(p)?, &mut z)?;
            n += 1;
        }
        if n == 0 {
            bail!("No hay nada que comprimir");
        }
        z.finish()?.flush()?;
        Ok(())
    })();
    match r {
        Ok(()) => mover(&tmp, zip),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Texto → letras sin tilde, minúsculas y guiones (ids de perfiles).
pub fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if c != '-' || (!o.is_empty() && !o.ends_with('-')) {
            o.push(c);
        }
    }
    o.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_estropeado_se_recupera_de_la_copia() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a/config.json");
        guardar_json(&f, &json!({"n": 1})).unwrap();
        guardar_json(&f, &json!({"n": 2})).unwrap();
        fs::write(&f, "{ roto").unwrap();
        assert_eq!(leer_json(&f).unwrap()["n"], 1);
        assert_eq!(leer_json(&f).unwrap()["n"], 1, "el archivo bueno queda reparado");
        assert!(leer_json(&d.path().join("no.json")).is_none());
    }

    #[test]
    fn rutas_que_intentan_salirse() {
        let b = Path::new("C:/base");
        for mala in ["../x", "a/../../x", "/x", "\\x", "C:/x", "C:x", "a\\..\\..\\x", "", ".", "a/.. /x", "mods/x.jar:oculto", "..."] {
            assert!(segura(b, mala).is_err(), "debería rechazar {mala:?}");
        }
        assert_eq!(segura(b, "mods/a.jar").unwrap(), b.join("mods").join("a.jar"));
        assert_eq!(segura(b, "./config\\b.txt").unwrap(), b.join("config").join("b.txt"));
    }

    #[test]
    fn nombres_de_archivo() {
        assert_eq!(nombre_archivo("..\\..\\mod.jar").unwrap(), "mod.jar");
        assert!(nombre_archivo("..").is_err());
        assert!(nombre_archivo("a:b.jar").is_err());
        assert_eq!(nombre_seguro("Mi/instancia: 1", "x"), "Mi_instancia_ 1");
        assert_eq!(nombre_seguro("..", "x"), "x");
        assert_eq!(slug("  María José ñ! "), "maria-jose-n");
    }

    #[test]
    fn zip_ida_y_vuelta_y_zip_malicioso() {
        let d = tempfile::tempdir().unwrap();
        let o = d.path().join("o");
        fs::create_dir_all(o.join("mods")).unwrap();
        fs::write(o.join("mods/a.jar"), "hola").unwrap();
        fs::write(o.join("no.txt"), "x").unwrap();
        let z = d.path().join("s.zip");
        comprimir(&z, &o, &|r| r != "no.txt").unwrap();
        let x = d.path().join("x");
        descomprimir(&z, &x).unwrap();
        assert_eq!(fs::read_to_string(x.join("mods/a.jar")).unwrap(), "hola");
        assert!(!x.join("no.txt").exists());

        let m = d.path().join("m.zip");
        let mut w = zip::ZipWriter::new(fs::File::create(&m).unwrap());
        w.start_file("../fuera.txt", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b"malo").unwrap();
        w.finish().unwrap();
        assert!(descomprimir(&m, &x).is_err());
        assert!(!d.path().join("fuera.txt").exists());
    }

    #[test]
    fn huellas() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a");
        fs::write(&f, "abc").unwrap();
        assert!(Huella::Sha1("A9993E364706816ABA3E25717850C26C9CD0D89D".into()).coincide(&f).unwrap());
        assert!(!Huella::Sha1("0".repeat(40)).coincide(&f).unwrap());
        assert_eq!(Huella::de(Some("corta"), None), None);
    }
}
