//! Iconos de mods, portadas de noticias y caras: se bajan y encogen en segundo plano y solo se guarda en memoria lo que se está viendo.
use egui::{Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, Vec2};
use nova_core::Core;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Al final de una dirección: la imagen se oscurece hacia abajo para poder escribir encima.
pub const SOMBRA: &str = "#sombra";
type Clave = (String, u32, u32);
enum Estado {
    Pedida,
    Lista(TextureHandle),
    Fallo,
}
struct Una {
    estado: Estado,
    visto: f64,
}
pub struct Imagenes {
    pedir: Sender<Clave>,
    l: RefCell<HashMap<Clave, Una>>,
}

fn preparar(b: &[u8], w: u32, h: u32, sombra: bool) -> Option<ColorImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?;
    let mut lim = image::Limits::default();
    lim.max_image_width = Some(6000);
    lim.max_image_height = Some(6000);
    lim.max_alloc = Some(120 << 20);
    r.limits(lim);
    let i = r.decode().ok()?;
    // las caras son dibujos de pocos píxeles: ampliadas deben verse cuadradas
    let f = if i.width() < w { image::imageops::FilterType::Nearest } else { image::imageops::FilterType::Triangle };
    let mut i = i.resize_to_fill(w, h, f).into_rgba8();
    if sombra {
        for (_, y, p) in i.enumerate_pixels_mut() {
            let k = 1.0 - 0.87 * ((y as f32 / h as f32 - 0.2) / 0.8).max(0.0);
            for c in &mut p.0[..3] {
                *c = (*c as f32 * k) as u8;
            }
        }
    }
    Some(ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &i))
}

impl Imagenes {
    pub fn nueva(core: Arc<Core>, listo: impl Fn(Clave, Option<ColorImage>) + Send + Sync + 'static) -> Self {
        let (tx, rx) = channel::<Clave>();
        let rx: Arc<Mutex<Receiver<Clave>>> = Arc::new(Mutex::new(rx));
        let listo = Arc::new(listo);
        for _ in 0..3 {
            let (rx, core, listo) = (rx.clone(), core.clone(), listo.clone());
            std::thread::spawn(move || loop {
                let Ok(k) = ({ rx.lock().unwrap_or_else(|e| e.into_inner()).recv() }) else { break };
                // una imagen estropeada no debe parar las demás
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Option<ColorImage> {
                    let u = k.0.trim_end_matches(SOMBRA);
                    if let Some(f) = u.strip_prefix("skin:") {
                        // la cara de una skin guardada
                        let c = crate::figura::cara(&crate::figura::leer(std::path::Path::new(f))?);
                        let i = image::imageops::resize(&c, k.1, k.2, image::imageops::FilterType::Nearest);
                        return Some(ColorImage::from_rgba_unmultiplied([k.1 as usize, k.2 as usize], &i));
                    }
                    let b = if u.starts_with("https:") { core.imagen(u).ok().map(|x| x.1) } else { core.imagen_local(u) };
                    b.and_then(|b| preparar(&b, k.1, k.2, k.0.ends_with(SOMBRA)))
                })).ok().flatten();
                listo(k, r);
            });
        }
        Self { pedir: tx, l: RefCell::default() }
    }
    pub fn llego(&self, ctx: &Context, k: Clave, i: Option<ColorImage>) {
        let estado = i.map_or(Estado::Fallo, |i| Estado::Lista(ctx.load_texture(&k.0, i, TextureOptions::NEAREST)));
        self.l.borrow_mut().insert(k, Una { estado, visto: ctx.input(|i| i.time) });
    }
    /// Pinta la imagen si ya está; si no, la pide y devuelve `false`.
    pub fn pintar(&self, p: &Painter, q: Rect, u: &str, redondo: f32, tinte: Color32) -> bool {
        if u.is_empty() {
            return false;
        }
        let (e, ahora) = (p.ctx().pixels_per_point(), p.ctx().input(|i| i.time));
        let t = (q.size() * e).round().max(Vec2::splat(1.0));
        let k = (u.to_string(), t.x as u32, t.y as u32);
        let mut l = self.l.borrow_mut();
        let x = l.entry(k.clone()).or_insert_with(|| {
            let _ = self.pedir.send(k);
            Una { estado: Estado::Pedida, visto: ahora }
        });
        x.visto = ahora;
        let Estado::Lista(tex) = &x.estado else { return false };
        let min = ((q.min.to_vec2() * e).round() / e).to_pos2();
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        p.add(egui::epaint::RectShape::filled(Rect::from_min_size(min, t / e), redondo, tinte).with_texture(tex.id(), uv));
        true
    }
    /// Al cambiar de página se suelta todo: volver a leerlo del disco es inmediato.
    pub fn vaciar(&self) {
        self.l.borrow_mut().retain(|_, x| matches!(x.estado, Estado::Pedida));
    }
    /// Suelta lo que hace un rato que no se ve.
    pub fn podar(&self, ahora: f64) {
        self.l.borrow_mut().retain(|_, x| matches!(x.estado, Estado::Pedida) || ahora - x.visto < 20.0);
    }
}
