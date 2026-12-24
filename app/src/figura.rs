//! La skin en 3D, dibujada por software: unas pocas cajas con su textura, sin tarjeta gráfica.
use egui::{pos2, vec2, Color32, ColorImage, Pos2, Rect, Sense, TextureHandle, TextureOptions, Ui};
use image::RgbaImage;
use std::path::Path;

type V3 = [f32; 3];
/// Una parte del cuerpo: medidas, centro, eje de giro, dónde empieza su textura y cuánto se infla.
struct Caja {
    t: V3,
    c: V3,
    eje: f32,
    giro: f32,
    uv: (u32, u32),
    mas: f32,
}

/// Lee una skin o una capa. Las antiguas de 64×32 se completan: el brazo y la pierna izquierdos copian a los derechos.
pub fn leer(f: &Path) -> Option<RgbaImage> {
    let im = image::open(f).ok()?.into_rgba8();
    match im.dimensions() {
        (64, 64) => Some(im),
        (64, 32) => {
            let mut o = RgbaImage::new(64, 64);
            image::imageops::replace(&mut o, &im, 0, 0);
            for (de, a) in [((0, 16), (16, 48)), ((40, 16), (32, 48))] {
                let p = image::imageops::crop_imm(&im, de.0, de.1, 16, 16).to_image();
                image::imageops::replace(&mut o, &p, a.0, a.1);
            }
            Some(o)
        }
        _ => None,
    }
}
/// Cara con el pelo encima, para las miniaturas.
pub fn cara(im: &RgbaImage) -> RgbaImage {
    let mut o = image::imageops::crop_imm(im, 8, 8, 8, 8).to_image();
    image::imageops::overlay(&mut o, &*image::imageops::crop_imm(im, 40, 8, 8, 8), 0, 0);
    o
}

fn cajas(fina: bool, paso: f32) -> Vec<Caja> {
    let a = if fina { 3.0 } else { 4.0 };
    let b = 4.0 + a / 2.0;
    let mut l = vec![];
    for (t, c, eje, giro, uv, capa, mas) in [
        ([8.0, 8.0, 8.0], [0.0, 12.0, 0.0], 8.0, 0.0, (0, 0), (32, 0), 0.5),
        ([8.0, 12.0, 4.0], [0.0, 2.0, 0.0], 8.0, 0.0, (16, 16), (16, 32), 0.25),
        ([a, 12.0, 4.0], [-b, 2.0, 0.0], 6.0, paso, (40, 16), (40, 32), 0.25),
        ([a, 12.0, 4.0], [b, 2.0, 0.0], 6.0, -paso, (32, 48), (48, 48), 0.25),
        ([4.0, 12.0, 4.0], [-2.0, -10.0, 0.0], -4.0, -paso, (0, 16), (0, 32), 0.25),
        ([4.0, 12.0, 4.0], [2.0, -10.0, 0.0], -4.0, paso, (16, 48), (0, 48), 0.25),
    ] {
        l.push(Caja { t, c, eje, giro, uv, mas: 0.0 });
        l.push(Caja { t, c, eje, giro, uv: capa, mas });
    }
    l
}

/// Dibuja la figura girada `giro` radianes en una imagen de `w`×`h` con fondo transparente.
pub fn dibujar(piel: &RgbaImage, capa: Option<&RgbaImage>, fina: bool, giro: f32, paso: f32, w: usize, h: usize) -> ColorImage {
    let mut px = vec![Color32::TRANSPARENT; w * h];
    let mut z = vec![f32::MIN; w * h];
    let esc = (h as f32 / 36.0).min(w as f32 / 20.0);
    let (sy, cy) = giro.sin_cos();
    let (sx, cx) = 0.16f32.sin_cos();
    // primero el giro de la extremidad, luego el del cuerpo y al final la inclinación de la cámara
    let girar = |p: V3, eje: f32, g: f32| -> V3 {
        let (s, c) = g.sin_cos();
        let (y, zz) = (p[1] - eje, p[2]);
        let (y, zz) = (eje + y * c - zz * s, y * s + zz * c);
        let (x, zz) = (p[0] * cy + zz * sy, -p[0] * sy + zz * cy);
        [x, y * cx - zz * sx, y * sx + zz * cx]
    };
    let mut cara = |tex: &RgbaImage, b: &Caja, p0: V3, u: V3, v: V3, uv: [f32; 4], opaca: bool| {
        let f = |p: V3| girar(p, b.eje, b.giro);
        let mas = |a: V3, b: V3| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
        let (o, a, d) = (f(p0), f(mas(p0, u)), f(mas(p0, v)));
        let (u, v) = ([a[0] - o[0], a[1] - o[1], a[2] - o[2]], [d[0] - o[0], d[1] - o[1], d[2] - o[2]]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
        // con «v» hacia abajo, la normal que mira a la cámara sale negativa
        let mira = -n[2] / l;
        if mira <= 0.0 && opaca || mira.abs() < 1e-3 {
            return;
        }
        let luz = 0.62 + 0.38 * (mira.abs() * 0.7 + (-n[1] / l) * 0.35 + (n[0] / l) * 0.12).clamp(0.0, 1.0);
        let pan = |p: V3| pos2(w as f32 / 2.0 + p[0] * esc, h as f32 / 2.0 - p[1] * esc);
        let (po, pu, pv) = (pan(o), vec2(u[0], -u[1]) * esc, vec2(v[0], -v[1]) * esc);
        let det = pu.x * pv.y - pu.y * pv.x;
        if det.abs() < 1e-4 {
            return;
        }
        let q = Rect::from_points(&[po, po + pu, po + pv, po + pu + pv]);
        for y in q.top().max(0.0) as usize..(q.bottom().ceil().max(0.0) as usize).min(h) {
            for x in q.left().max(0.0) as usize..(q.right().ceil().max(0.0) as usize).min(w) {
                let r: egui::Vec2 = Pos2::new(x as f32 + 0.5, y as f32 + 0.5) - po;
                let (s, t) = ((r.x * pv.y - r.y * pv.x) / det, (pu.x * r.y - pu.y * r.x) / det);
                if !(0.0..1.0).contains(&s) || !(0.0..1.0).contains(&t) {
                    continue;
                }
                let zz = o[2] + u[2] * s + v[2] * t;
                let i = y * w + x;
                if zz <= z[i] {
                    continue;
                }
                let c = tex.get_pixel(((uv[0] + uv[2] * s) as u32).min(tex.width() - 1), ((uv[1] + uv[3] * t) as u32).min(tex.height() - 1)).0;
                if !opaca && c[3] < 128 {
                    continue;
                }
                z[i] = zz;
                px[i] = Color32::from_rgb((c[0] as f32 * luz) as u8, (c[1] as f32 * luz) as u8, (c[2] as f32 * luz) as u8);
            }
        }
    };
    let mut caja = |tex: &RgbaImage, b: &Caja, opaca: bool| {
        let (tw, th, td) = (b.t[0], b.t[1], b.t[2]);
        let (w, h, d) = (tw / 2.0 + b.mas, th / 2.0 + b.mas, td / 2.0 + b.mas);
        let (x, y, c) = (b.c[0], b.c[1], b.c[2]);
        let (u, v) = (b.uv.0 as f32, b.uv.1 as f32);
        let abajo = [0.0, -2.0 * h, 0.0];
        cara(tex, b, [x - w, y + h, c + d], [2.0 * w, 0.0, 0.0], abajo, [u + td, v + td, tw, th], opaca);
        cara(tex, b, [x + w, y + h, c - d], [-2.0 * w, 0.0, 0.0], abajo, [u + 2.0 * td + tw, v + td, tw, th], opaca);
        cara(tex, b, [x - w, y + h, c - d], [0.0, 0.0, 2.0 * d], abajo, [u, v + td, td, th], opaca);
        cara(tex, b, [x + w, y + h, c + d], [0.0, 0.0, -2.0 * d], abajo, [u + td + tw, v + td, td, th], opaca);
        cara(tex, b, [x - w, y + h, c - d], [2.0 * w, 0.0, 0.0], [0.0, 0.0, 2.0 * d], [u + td, v, tw, td], opaca);
        cara(tex, b, [x - w, y - h, c + d], [2.0 * w, 0.0, 0.0], [0.0, 0.0, -2.0 * d], [u + td + tw, v, tw, td], opaca);
    };
    for b in cajas(fina, paso) {
        caja(piel, &b, b.mas == 0.0);
    }
    if let Some(k) = capa.filter(|k| k.width() >= 64 && k.height() >= 32) {
        // la cara buena de la capa mira hacia atrás
        let b = Caja { t: [10.0, 16.0, 1.0], c: [0.0, 0.0, -2.8], eje: 8.0, giro: 0.12, uv: (0, 0), mas: 0.0 };
        let (x, y) = (5.0, 8.0);
        cara(k, &b, [x, y, -3.3], [-10.0, 0.0, 0.0], [0.0, -16.0, 0.0], [1.0, 1.0, 10.0, 16.0], true);
        cara(k, &b, [-x, y, -2.3], [10.0, 0.0, 0.0], [0.0, -16.0, 0.0], [12.0, 1.0, 10.0, 16.0], true);
        cara(k, &b, [-x, y, -3.3], [0.0, 0.0, 1.0], [0.0, -16.0, 0.0], [0.0, 1.0, 1.0, 16.0], true);
        cara(k, &b, [x, y, -2.3], [0.0, 0.0, -1.0], [0.0, -16.0, 0.0], [11.0, 1.0, 1.0, 16.0], true);
    }
    ColorImage::new([w, h], px)
}

/// El visor: gira solo y se puede arrastrar.
pub struct Figura {
    piel: Option<RgbaImage>,
    capa: Option<RgbaImage>,
    fina: bool,
    pub giro: f32,
    paso: f32,
    ult: f64,
    pub quieta: bool,
    tex: Option<TextureHandle>,
    sucia: bool,
    par: bool,
}
impl Default for Figura {
    fn default() -> Self {
        Self { piel: None, capa: None, fina: false, giro: 0.5, paso: 0.0, ult: 0.0, quieta: false, tex: None, sucia: true, par: false }
    }
}
impl Figura {
    pub fn poner(&mut self, piel: Option<RgbaImage>, fina: bool) {
        (self.piel, self.fina, self.sucia) = (piel, fina, true);
    }
    pub fn poner_capa(&mut self, capa: Option<RgbaImage>) {
        (self.capa, self.sucia) = (capa, true);
    }
    pub fn hay(&self) -> bool {
        self.piel.is_some()
    }
    pub fn cara(&self) -> Option<RgbaImage> {
        self.piel.as_ref().map(cara)
    }
    pub fn ver(&mut self, ui: &mut Ui, lado: egui::Vec2, animar: bool) {
        let (q, r) = ui.allocate_exact_size(lado, Sense::drag());
        let Some(piel) = &self.piel else { return };
        let ahora = ui.input(|i| i.time);
        let anda = animar && !self.quieta && ui.input(|i| i.focused);
        if r.dragged() {
            self.giro += r.drag_delta().x * 0.012;
            self.sucia |= r.drag_delta().x != 0.0;
        } else if anda && ahora - self.ult >= 0.062 {
            let k = (ahora - self.ult).min(0.2) as f32;
            self.giro += 0.45 * k;
            self.paso += 3.2 * k;
            self.sucia = true;
        }
        if anda || r.dragged() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(66));
        }
        r.on_hover_cursor(egui::CursorIcon::Grab);
        let e = ui.ctx().pixels_per_point();
        let t = [(q.width() * e) as usize, (q.height() * e) as usize];
        if t[0] == 0 || t[1] == 0 {
            return;
        }
        if self.sucia || self.tex.as_ref().is_none_or(|x| x.resolution() != t) {
            let im = dibujar(piel, self.capa.as_ref(), self.fina, self.giro, self.paso.sin() * 0.45, t[0], t[1]);
            match &mut self.tex {
                // cambiar solo el contenido evita repintar la ventana entera
                Some(x) if x.resolution() == t => x.set_partial([0, 0], im, TextureOptions::NEAREST),
                x => *x = Some(ui.ctx().load_texture("figura", im, TextureOptions::NEAREST)),
            }
            (self.sucia, self.ult, self.par) = (false, ahora, !self.par);
        }
        if let Some(x) = &self.tex {
            // el borde de la textura cambia una pizca en cada dibujo: así se nota que hay que repintar este trozo
            let fin = if self.par { 1.0 } else { 0.99999 };
            let min = ((q.min.to_vec2() * e).round() / e).to_pos2();
            ui.painter().add(egui::epaint::RectShape::filled(Rect::from_min_size(min, vec2(t[0] as f32, t[1] as f32) / e), 0.0, Color32::WHITE).with_texture(x.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(fin, 1.0))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Cada zona de la skin, de un color: por delante se ve la cara y al girarla, la nuca.
    #[test]
    fn delante_y_detras() {
        let mut p = RgbaImage::new(64, 64);
        let mut pinta = |x: u32, y: u32, w: u32, h: u32, c: [u8; 3]| for j in y..y + h { for i in x..x + w { p.put_pixel(i, j, image::Rgba([c[0], c[1], c[2], 255])) } };
        pinta(8, 8, 8, 8, [250, 0, 0]);
        pinta(24, 8, 8, 8, [0, 250, 0]);
        pinta(20, 20, 8, 12, [0, 0, 250]);
        let en = |g: f32, x: usize, y: usize| { let i = dibujar(&p, None, false, g, 0.0, 200, 360); i.pixels()[y * 200 + x] };
        let a = en(0.0, 100, 60);
        assert!(a.r() > 120 && a.g() == 0, "{a:?}");
        let b = en(std::f32::consts::PI, 100, 60);
        assert!(b.g() > 120 && b.r() == 0, "{b:?}");
        assert!(en(0.0, 100, 160).b() > 120);
        assert_eq!(en(0.0, 2, 2), Color32::TRANSPARENT);
        assert_eq!(cara(&p).get_pixel(3, 3).0, [250, 0, 0, 255]);
    }
}
