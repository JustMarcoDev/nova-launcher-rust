//! NBT, el formato de `level.dat` y `servers.dat`: lectura con límites y escritura sin perder nada.
use crate::bail;
use crate::error::Result;
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::io::Read;

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Bytes(Vec<u8>),
    Texto(String),
    Lista(u8, Vec<Tag>),
    Grupo(Vec<(String, Tag)>),
    I32s(Vec<i32>),
    I64s(Vec<i64>),
}
impl Tag {
    fn tipo(&self) -> u8 {
        match self {
            Tag::I8(_) => 1,
            Tag::I16(_) => 2,
            Tag::I32(_) => 3,
            Tag::I64(_) => 4,
            Tag::F32(_) => 5,
            Tag::F64(_) => 6,
            Tag::Bytes(_) => 7,
            Tag::Texto(_) => 8,
            Tag::Lista(..) => 9,
            Tag::Grupo(_) => 10,
            Tag::I32s(_) => 11,
            Tag::I64s(_) => 12,
        }
    }
    pub fn get(&self, k: &str) -> Option<&Tag> {
        match self {
            Tag::Grupo(l) => l.iter().find(|x| x.0 == k).map(|x| &x.1),
            _ => None,
        }
    }
    pub fn texto(&self) -> &str {
        match self {
            Tag::Texto(s) => s,
            _ => "",
        }
    }
    pub fn entero(&self) -> i64 {
        match self {
            Tag::I8(x) => (*x).into(),
            Tag::I16(x) => (*x).into(),
            Tag::I32(x) => (*x).into(),
            Tag::I64(x) => *x,
            _ => 0,
        }
    }
}

struct Lector<'a>(&'a [u8]);
impl Lector<'_> {
    fn tomar(&mut self, n: usize) -> Result<&[u8]> {
        if n > self.0.len() {
            bail!("NBT cortado");
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn n<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.tomar(N)?.try_into().expect("se han tomado N bytes"))
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.n::<1>()?[0])
    }
    fn largo(&mut self, cada: usize) -> Result<usize> {
        let n = i32::from_be_bytes(self.n()?);
        if n < 0 || (n as usize).saturating_mul(cada) > self.0.len() {
            bail!("NBT roto");
        }
        Ok(n as usize)
    }
    fn texto(&mut self) -> Result<String> {
        let n = u16::from_be_bytes(self.n()?) as usize;
        Ok(String::from_utf8_lossy(self.tomar(n)?).into_owned())
    }
    fn valor(&mut self, t: u8, hondo: u8) -> Result<Tag> {
        if hondo > 64 {
            bail!("NBT demasiado anidado");
        }
        Ok(match t {
            1 => Tag::I8(self.u8()? as i8),
            2 => Tag::I16(i16::from_be_bytes(self.n()?)),
            3 => Tag::I32(i32::from_be_bytes(self.n()?)),
            4 => Tag::I64(i64::from_be_bytes(self.n()?)),
            5 => Tag::F32(f32::from_be_bytes(self.n()?)),
            6 => Tag::F64(f64::from_be_bytes(self.n()?)),
            7 => {
                let n = self.largo(1)?;
                Tag::Bytes(self.tomar(n)?.to_vec())
            }
            8 => Tag::Texto(self.texto()?),
            9 => {
                let e = self.u8()?;
                let n = self.largo(usize::from(e != 0))?;
                if e == 0 && n > 0 {
                    bail!("NBT roto");
                }
                Tag::Lista(e, (0..n).map(|_| self.valor(e, hondo + 1)).collect::<Result<_>>()?)
            }
            10 => {
                let mut l = vec![];
                loop {
                    match self.u8()? {
                        0 => break,
                        t => {
                            let k = self.texto()?;
                            l.push((k, self.valor(t, hondo + 1)?));
                        }
                    }
                }
                Tag::Grupo(l)
            }
            11 => Tag::I32s((0..self.largo(4)?).map(|_| Ok(i32::from_be_bytes(self.n()?))).collect::<Result<_>>()?),
            12 => Tag::I64s((0..self.largo(8)?).map(|_| Ok(i64::from_be_bytes(self.n()?))).collect::<Result<_>>()?),
            t => bail!("Etiqueta NBT desconocida {t}"),
        })
    }
}

/// Lee un NBT, comprimido con gzip o no, y devuelve el grupo raíz.
pub fn leer(b: &[u8]) -> Result<Tag> {
    let mut v = vec![];
    let b = if b.starts_with(&[0x1f, 0x8b]) {
        GzDecoder::new(b).take(64 << 20).read_to_end(&mut v)?;
        &v
    } else {
        b
    };
    let mut l = Lector(b);
    if l.u8()? != 10 {
        bail!("El archivo no es un NBT");
    }
    l.texto()?;
    l.valor(10, 0)
}

fn poner_texto(o: &mut Vec<u8>, s: &str) {
    let b = &s.as_bytes()[..s.len().min(u16::MAX.into())];
    o.extend((b.len() as u16).to_be_bytes());
    o.extend(b);
}
fn poner(o: &mut Vec<u8>, t: &Tag) {
    let largo = |o: &mut Vec<u8>, n: usize| o.extend((n as i32).to_be_bytes());
    match t {
        Tag::I8(x) => o.push(*x as u8),
        Tag::I16(x) => o.extend(x.to_be_bytes()),
        Tag::I32(x) => o.extend(x.to_be_bytes()),
        Tag::I64(x) => o.extend(x.to_be_bytes()),
        Tag::F32(x) => o.extend(x.to_be_bytes()),
        Tag::F64(x) => o.extend(x.to_be_bytes()),
        Tag::Bytes(x) => {
            largo(o, x.len());
            o.extend(x);
        }
        Tag::Texto(x) => poner_texto(o, x),
        Tag::Lista(e, l) => {
            o.push(*e);
            largo(o, l.len());
            l.iter().for_each(|x| poner(o, x));
        }
        Tag::Grupo(l) => {
            for (k, x) in l {
                o.push(x.tipo());
                poner_texto(o, k);
                poner(o, x);
            }
            o.push(0);
        }
        Tag::I32s(l) => {
            largo(o, l.len());
            l.iter().for_each(|x| o.extend(x.to_be_bytes()));
        }
        Tag::I64s(l) => {
            largo(o, l.len());
            l.iter().for_each(|x| o.extend(x.to_be_bytes()));
        }
    }
}
/// Sin comprimir, como guarda Minecraft `servers.dat`.
pub fn escribir(t: &Tag) -> Vec<u8> {
    let mut o = vec![10, 0, 0];
    poner(&mut o, t);
    o
}

/// Lo que se enseña de un mundo: nombre, modo, versión y última vez que se jugó.
pub fn mundo(b: &[u8]) -> Value {
    let r = leer(b).ok();
    let d = r.as_ref().and_then(|r| r.get("Data"));
    let g = |k: &str| d.and_then(|d| d.get(k));
    let modo = match g("GameType").map_or(0, Tag::entero) {
        _ if g("hardcore").is_some_and(|x| x.entero() != 0) => "hardcore",
        1 => "creative",
        2 => "adventure",
        3 => "spectator",
        _ => "survival",
    };
    json!({
        "name": g("LevelName").map_or("", Tag::texto), "mode": modo, "last": g("LastPlayed").map_or(0, Tag::entero).max(0),
        "ver": g("Version").and_then(|v| v.get("Name")).map_or("", Tag::texto),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        let t = Tag::Grupo(vec![
            ("a".into(), Tag::I8(-3)), ("b".into(), Tag::Lista(10, vec![Tag::Grupo(vec![("ñ".into(), Tag::Texto("hola".into()))])])), ("c".into(), Tag::Lista(0, vec![])),
            ("d".into(), Tag::I64s(vec![1, -2])), ("e".into(), Tag::F64(1.5)), ("f".into(), Tag::Bytes(vec![1, 2])), ("g".into(), Tag::I32s(vec![7])), ("h".into(), Tag::I16(9)), ("i".into(), Tag::F32(0.5)),
        ]);
        let b = escribir(&t);
        assert_eq!(leer(&b).unwrap(), t);
        for n in 0..b.len() {
            assert!(leer(&b[..n]).is_err(), "cortado en {n}");
        }
        // una lista que dice tener 2000 millones de elementos no reserva memoria
        assert!(leer(&[10, 0, 0, 9, 0, 0, 1, 0x7f, 0xff, 0xff, 0xff]).is_err());
    }
    #[test]
    fn mundo_de_pruebas() {
        let m = mundo(include_bytes!("../recursos/banco/NovaBench/level.dat"));
        assert!(!m["name"].as_str().unwrap().is_empty(), "{m}");
        assert_eq!(mundo(b"x")["mode"], "survival");
    }
}
