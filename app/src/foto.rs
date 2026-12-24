//! «Usar el fondo del menú de Nova»: la imagen o el vídeo que se eligió para el juego, también detrás del launcher.
use crate::pintor::Caja;
use image::RgbImage;
use nova_core::nvb;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Un vídeo ya convertido: fotogramas JPEG con un índice delante. Se leen del disco de uno en uno.
struct Cinta {
    f: File,
    indice: Vec<u32>,
    fps: f32,
}
impl Cinta {
    fn abrir(p: &Path) -> Option<Self> {
        let mut f = File::open(p).ok()?;
        let mut c = [0u8; 16];
        f.read_exact(&mut c).ok()?;
        let n = u32::from_le_bytes(c[4..8].try_into().ok()?);
        if &c[..4] != b"NVB1" || !(1..=20_000).contains(&n) {
            return None;
        }
        let mut b = vec![0u8; (n as usize + 1) * 4];
        f.read_exact(&mut b).ok()?;
        let indice = b.as_chunks::<4>().0.iter().map(|x| u32::from_le_bytes(*x)).collect();
        Some(Self { f, indice, fps: (u16::from_le_bytes([c[8], c[9]]) as f32).clamp(1.0, 30.0) })
    }
    fn total(&self) -> usize {
        self.indice.len() - 1
    }
    fn leer(&mut self, n: usize) -> Option<RgbImage> {
        let (a, b) = (*self.indice.get(n)?, *self.indice.get(n + 1)?);
        let t = b.checked_sub(a).filter(|t| (1..20_000_000).contains(t))?;
        self.f.seek(SeekFrom::Start(a as u64)).ok()?;
        let mut d = vec![0u8; t as usize];
        self.f.read_exact(&mut d).ok()?;
        Some(image::load_from_memory_with_format(&d, image::ImageFormat::Jpeg).ok()?.into_rgb8())
    }
}

pub struct Foto {
    pub de: PathBuf,
    im: RgbImage,
    cinta: Option<Cinta>,
    n: usize,
    t: f32,
    px: Vec<u32>,
    w: usize,
    h: usize,
    /// Cuánto se oscurece (sobre 256) para que se pueda leer lo de encima.
    luz: u32,
}
impl Foto {
    pub fn abrir(p: &Path) -> Option<Self> {
        let (im, cinta) = if p.extension().is_some_and(|e| e == "nvb") {
            let mut c = Cinta::abrir(p)?;
            (c.leer(0)?, Some(c).filter(|c| c.total() > 1))
        } else {
            let mut r = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?;
            let mut l = image::Limits::default();
            l.max_alloc = Some(400 << 20);
            r.limits(l);
            let i = r.decode().ok()?;
            (if i.width() > 1920 || i.height() > 1200 { i.resize(1920, 1200, image::imageops::FilterType::Triangle) } else { i }.into_rgb8(), None)
        };
        Some(Self { de: p.into(), im, cinta, n: 0, t: 0.0, px: vec![], w: 0, h: 0, luz: 0 })
    }
    /// Fotogramas por segundo, si se mueve.
    pub fn fps(&self) -> Option<f32> {
        self.cinta.as_ref().map(|c| c.fps)
    }
    /// Devuelve `true` si hay que repintarlo todo.
    pub fn preparar(&mut self, w: usize, h: usize, luz: u32) -> bool {
        let cambia = (self.w, self.h, self.luz) != (w, h, luz);
        if cambia {
            (self.w, self.h, self.luz) = (w, h, luz);
            self.escalar();
        }
        cambia
    }
    /// Llena la ventana recortando lo que sobra. Con interpolación: el original suele ser más pequeño o más grande.
    fn escalar(&mut self) {
        let (iw, ih) = (self.im.width() as usize, self.im.height() as usize);
        self.px.resize(self.w * self.h, 0);
        if iw < 2 || ih < 2 || self.w == 0 || self.h == 0 {
            return;
        }
        let k = (iw as f32 / self.w as f32).min(ih as f32 / self.h as f32);
        let (dx, dy) = ((iw as f32 - self.w as f32 * k) / 2.0, (ih as f32 - self.h as f32 * k) / 2.0);
        let en = |x: usize, d: f32, max: usize| {
            let v = ((x as f32 + 0.5) * k + d - 0.5).clamp(0.0, max as f32 - 1.001);
            (v as usize, (v.fract() * 256.0) as u32)
        };
        let col: Vec<(usize, u32)> = (0..self.w).map(|x| en(x, dx, iw)).collect();
        let (b, luz) = (self.im.as_raw(), self.luz);
        for (y, fila) in self.px.chunks_exact_mut(self.w).enumerate() {
            let (y0, fy) = en(y, dy, ih);
            let (a, c) = (&b[y0 * iw * 3..(y0 + 1) * iw * 3], &b[(y0 + 1) * iw * 3..(y0 + 2) * iw * 3]);
            for (d, &(x, fx)) in fila.iter_mut().zip(&col) {
                let i = x * 3;
                let m = |n: usize| {
                    let s = a[i + n] as u32 * (256 - fx) + a[i + 3 + n] as u32 * fx;
                    let t = c[i + n] as u32 * (256 - fx) + c[i + 3 + n] as u32 * fx;
                    (((s * (256 - fy) + t * fy) >> 16) * luz) >> 8
                };
                *d = m(0) << 16 | m(1) << 8 | m(2);
            }
        }
    }
    /// Pasa el vídeo `s` segundos; `true` si cambió el fotograma.
    pub fn avanzar(&mut self, s: f32) -> bool {
        let Some(c) = &mut self.cinta else { return false };
        self.t = (self.t + s) % (c.total() as f32 / c.fps);
        let n = ((self.t * c.fps) as usize).min(c.total() - 1);
        if n == self.n {
            return false;
        }
        self.n = n;
        let Some(i) = c.leer(n) else { return false };
        self.im = i;
        self.escalar();
        true
    }
    pub fn pintar(&self, buf: &mut [u32], z: Caja) {
        for y in z.y0..z.y1 {
            let f = y as usize * self.w;
            let r = f + z.x0 as usize..f + z.x1 as usize;
            if let (Some(d), Some(o)) = (buf.get_mut(r.clone()), self.px.get(r)) {
                d.copy_from_slice(o);
            }
        }
    }
}
/// ¿Lo puede pintar el launcher?
pub fn vale(p: &Path) -> bool {
    p.extension().is_some_and(|e| e == "nvb") || nvb::es_imagen(&p.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn llena_la_ventana_y_oscurece() {
        let d = std::env::temp_dir().join(format!("nova-foto-{}.png", std::process::id()));
        RgbImage::from_fn(80, 40, |x, _| if x < 40 { image::Rgb([200, 0, 0]) } else { image::Rgb([0, 200, 0]) }).save(&d).unwrap();
        let mut f = Foto::abrir(&d).unwrap();
        assert!(f.fps().is_none() && f.preparar(100, 100, 128) && !f.preparar(100, 100, 128));
        let mut b = vec![0u32; 10_000];
        f.pintar(&mut b, Caja::new(0, 0, 100, 100));
        assert_eq!((b[5050 - 40], b[5050 + 40]), (100 << 16, 100 << 8));
        std::fs::remove_file(d).unwrap();
        // un vídeo de dos fotogramas pasado por el mismo formato que lee el juego
        let j = |c: [u8; 3]| { let mut v = vec![]; image::codecs::jpeg::JpegEncoder::new(&mut v).encode_image(&RgbImage::from_pixel(16, 16, image::Rgb(c))).unwrap(); v };
        let (x, y) = (j([250, 250, 250]), j([0, 0, 0]));
        let mut v = b"NVB1".to_vec();
        v.extend(2u32.to_le_bytes());
        for n in [10u16, 16, 16, 0] { v.extend(n.to_le_bytes()) }
        for n in [28, 28 + x.len(), 28 + x.len() + y.len()] { v.extend((n as u32).to_le_bytes()) }
        v.extend(x);
        v.extend(y);
        let d = std::env::temp_dir().join(format!("nova-foto-{}.nvb", std::process::id()));
        std::fs::write(&d, v).unwrap();
        let mut f = Foto::abrir(&d).unwrap();
        f.preparar(8, 8, 256);
        assert!(f.px[9] & 255 > 230);
        assert!(!f.avanzar(0.05) && f.avanzar(0.08) && f.px[9] & 255 < 20);
        drop(f);
        std::fs::remove_file(d).unwrap();
    }
}
