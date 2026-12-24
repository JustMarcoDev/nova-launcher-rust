//! Imágenes para compartir (1080×1350): se dibujan con la misma interfaz, en memoria, y se copian al portapapeles.
use crate::app::App;
use crate::controles::*;
use crate::idioma::t;
use crate::pintor::{Caja, Pintor};
use crate::{fuentes, icono};
use egui::{pos2, vec2, Color32, Context, Mesh, Painter, Pos2, RawInput, Rect, Shape, Stroke, StrokeKind};

const W: usize = 1080;
const H: usize = 1350;
pub const GRIS: Color32 = Color32::from_rgb(0x9a, 0x9a, 0xc0);

/// Texto con la línea de base en `p`, recortado a `ancho`.
pub fn letra(p: &Painter, en: Pos2, tam: f32, c: Color32, neg: bool, s: &str, ancho: f32) {
    let mut j = rico(s, tam, c, neg);
    j.wrap = egui::text::TextWrapping::truncate_at_width(ancho);
    let g = p.layout_job(j);
    p.galley(en - vec2(0.0, tam), g, c);
}
pub fn caja(p: &Painter, q: Rect, tam: f32, l: &str, v: &str, s: &str) {
    p.rect_filled(q, 28.0, Color32::from_white_alpha(18));
    letra(p, q.min + vec2(36.0, 58.0), 30.0, GRIS, false, &t(l), q.width() - 72.0);
    letra(p, q.min + vec2(36.0, 62.0 + tam * 1.2), tam, Color32::WHITE, true, v, q.width() - 72.0);
    if !s.is_empty() {
        letra(p, q.min + vec2(36.0, 166.0), 28.0, GRIS, false, s, q.width() - 72.0);
    }
}
pub fn borde(p: &Painter, q: Rect, c: Color32) {
    p.rect_stroke(q, 28.0, Stroke::new(3.0, c), StrokeKind::Inside);
}

/// Fondo, logo y nombre; `f` pinta lo demás. Lo cuelga en el portapapeles.
pub fn copiar(a: &mut App, f: impl Fn(&Context, &Painter)) {
    let im = pintar(f);
    let d = a.core.root.join("cache").join("compartir.png");
    a.tarea(move |c| {
        std::fs::create_dir_all(d.parent().unwrap_or(&d))?;
        im.save(&d).map_err(|_| nova_core::error::Error::new("No se pudo crear la imagen"))?;
        c.host.copiar_imagen(&d)
    }, |a, r| match r { Ok(()) => a.flash("Imagen copiada al portapapeles ✓"), Err(e) => a.flash(e.msg) });
}
pub fn pintar(f: impl Fn(&Context, &Painter)) -> image::RgbImage {
    let ctx = Context::default();
    fuentes::poner(&ctx, "Segoe UI", false, false);
    let (mut p, mut b) = (Pintor::default(), vec![0u32; W * H]);
    let q = Rect::from_min_size(Pos2::ZERO, vec2(W as f32, H as f32));
    let ac = tm().ac;
    // la primera vuelta solo prepara las letras
    for _ in 0..2 {
        let sal = ctx.run_ui(RawInput { screen_rect: Some(q), ..Default::default() }, |ui| {
            let p = ui.ctx().layer_painter(egui::LayerId::background());
            let (a, c) = (Color32::from_rgb(0x0b, 0x0d, 0x1c), Color32::from_rgb(0x1d, 0x14, 0x42));
            let mut m = Mesh::default();
            for (x, k) in [(q.left_top(), a), (q.right_top(), mezcla(a, c, 0.5)), (q.left_bottom(), mezcla(a, c, 0.5)), (q.right_bottom(), c)] {
                m.colored_vertex(x, k);
            }
            m.add_triangle(0, 1, 2);
            m.add_triangle(1, 3, 2);
            p.add(Shape::mesh(m));
            p.circle_filled(pos2(915.0, 225.0), 330.0, ac.gamma_multiply(0.18));
            icono::logo(&p, pos2(128.0, 118.0), 92.0, ac);
            letra(&p, pos2(196.0, 132.0), 44.0, Color32::WHITE, true, "Nova Launcher", 500.0);
            f(ui.ctx(), &p);
            letra(&p, pos2(80.0, 1290.0), 30.0, GRIS, false, &t("Hecho con Nova Launcher"), 920.0);
        });
        p.texturas(&sal.textures_delta);
        b.fill(0);
        p.pintar(&mut b, W, Caja::new(0, 0, W as i32, H as i32), &ctx.tessellate(sal.shapes, 1.0), 1.0);
        p.soltar(&sal.textures_delta);
    }
    icono::olvidar();
    image::RgbImage::from_fn(W as u32, H as u32, |x, y| {
        let c = b[y as usize * W + x as usize];
        image::Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8])
    })
}
