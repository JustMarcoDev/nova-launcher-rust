//! Fondos del menú de Nova: fotos y vídeos convertidos a NVB1 (fotogramas JPEG empaquetados), el formato que lee el mod.
use crate::error::{Error, Result};
use crate::{bail, datos};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{GenericImageView, RgbImage};
use std::path::{Path, PathBuf};

pub const MEDIOS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "mp4", "m4v", "mov", "webm", "mkv"];
fn ext(f: &str) -> String {
    f.rsplit_once('.').map_or(String::new(), |x| x.1.to_lowercase())
}
pub fn es_medio(f: &str) -> bool {
    MEDIOS.contains(&ext(f).as_str())
}
pub fn es_imagen(f: &str) -> bool {
    MEDIOS[..6].contains(&ext(f).as_str())
}

/// Imagen que llena `w`×`h` recortando lo que sobra.
pub fn cubrir(im: &image::DynamicImage, w: u32, h: u32) -> RgbImage {
    let (a, b) = im.dimensions();
    let k = (w as f64 / a as f64).max(h as f64 / b as f64);
    let (cw, ch) = (((w as f64 / k).round() as u32).clamp(1, a), ((h as f64 / k).round() as u32).clamp(1, b));
    im.crop_imm((a - cw) / 2, (b - ch) / 2, cw, ch).resize_exact(w, h, FilterType::Triangle).to_rgb8()
}
fn jpeg(im: &RgbImage, q: u8) -> Result<Vec<u8>> {
    let mut v = vec![];
    JpegEncoder::new_with_quality(&mut v, q).encode_image(im).map_err(|_| Error::new("No se pudo convertir la imagen"))?;
    Ok(v)
}
fn escribir(f: &Path, fps: u16, w: u32, h: u32, fr: &[Vec<u8>]) -> Result<()> {
    let mut v = b"NVB1".to_vec();
    v.extend((fr.len() as u32).to_le_bytes());
    for x in [fps, w as u16, h as u16, 0] {
        v.extend(x.to_le_bytes());
    }
    let mut p = 16 + 4 * (fr.len() + 1);
    for x in fr {
        v.extend((p as u32).to_le_bytes());
        p += x.len();
    }
    v.extend((p as u32).to_le_bytes());
    fr.iter().for_each(|x| v.extend(x));
    let t = datos::con_sufijo(f, ".tmp");
    std::fs::write(&t, v)?;
    datos::mover(&t, f)
}
fn ligero(f: &Path) -> PathBuf {
    f.with_extension("720.nvb")
}

/// `bajo`: solo la copia de 720p (Modo bajo consumo).
pub fn convertir(o: &Path, dst: &Path, bajo: bool, avance: &dyn Fn(f64)) -> Result<()> {
    let n = o.to_string_lossy();
    let (w, h) = if bajo { (1280, 720) } else { (1920, 1080) };
    if !es_imagen(&n) {
        return video(o, dst, w, h, avance);
    }
    let mut r = image::ImageReader::open(o)?.with_guessed_format()?;
    r.limits({
        let mut l = image::Limits::default();
        l.max_alloc = Some(400 << 20);
        l
    });
    let im = r.decode().map_err(|_| Error::new("No se pudo leer la imagen"))?;
    escribir(dst, 1, w, h, &[jpeg(&cubrir(&im, w, h), 85)?])?;
    if !bajo {
        escribir(&ligero(dst), 1, 1280, 720, &[jpeg(&cubrir(&im, 1280, 720), 72)?])?;
    }
    Ok(())
}

const FPS: usize = 15;
const MAX_S: usize = 20;
/// Hasta 20 s a 15 imágenes por segundo; el final se funde con el principio para que el bucle no dé un salto.
#[cfg(windows)]
fn video(o: &Path, dst: &Path, w: u32, h: u32, avance: &dyn Fn(f64)) -> Result<()> {
    let mut v = crate::medios::Video::abrir(o)?;
    let total = ((v.dura * FPS as f64) as usize).clamp(4, MAX_S * FPS);
    let k = FPS.min(total / 3);
    let doble = w > 1280;
    let (mut inicio, mut fin): (Vec<RgbImage>, Vec<RgbImage>) = (vec![], vec![]);
    let (mut fr, mut fr2) = (vec![vec![]; total - k], vec![vec![]; total - k]);
    let mut poner = |i: usize, im: &RgbImage| -> Result<()> {
        fr[i] = jpeg(im, 78)?;
        if doble {
            fr2[i] = jpeg(&image::imageops::resize(im, 1280, 720, FilterType::Triangle), 72)?;
        }
        Ok(())
    };
    let mut ult: Option<RgbImage> = None;
    for i in 0..total {
        if let Some(im) = v.hasta(i as f64 / FPS as f64)? {
            ult = Some(cubrir(&image::DynamicImage::ImageRgb8(im), w, h));
        }
        // si el vídeo acaba antes, se repite su última imagen
        let Some(im) = &ult else { bail!("El vídeo no tiene imagen") };
        if i < k {
            inicio.push(im.clone());
        } else if i >= total - k {
            fin.push(im.clone());
        } else {
            poner(i, im)?;
        }
        if i % 5 == 0 {
            avance((i + 1) as f64 / total as f64);
        }
    }
    for i in 0..k {
        let a = (i * 256 / k) as u32;
        let mut im = std::mem::take(&mut fin[i]);
        for (x, y) in im.iter_mut().zip(inicio[i].iter()) {
            *x = ((u32::from(*x) * (256 - a) + u32::from(*y) * a) >> 8) as u8;
        }
        poner(i, &im)?;
    }
    escribir(dst, FPS as u16, w, h, &fr)?;
    if doble { escribir(&ligero(dst), FPS as u16, 1280, 720, &fr2) } else { Ok(()) }
}
#[cfg(not(windows))]
fn video(_: &Path, _: &Path, _: u32, _: u32, _: &dyn Fn(f64)) -> Result<()> {
    bail!("Los vídeos solo se pueden convertir en Windows")
}
