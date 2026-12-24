//! Dibuja por software lo que produce egui. Sin OpenGL ni Direct3D: solo cargar el controlador de la gráfica ya gasta más memoria que todo el launcher.
use egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Mesh, Primitive, Vertex};
use egui::{Color32, TextureId, TexturesDelta};
use std::collections::HashMap;

/// Rectángulo en píxeles; `x1` e `y1` quedan fuera.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Caja {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl Caja {
    pub fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }
    pub fn cruce(self, o: Caja) -> Caja {
        Caja { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    pub fn vacia(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
}

enum Pixeles {
    /// Letras: solo cobertura, un byte por punto.
    Alfa(Vec<u8>),
    Color(Vec<Color32>),
}
struct Textura {
    w: usize,
    h: usize,
    px: Pixeles,
}
impl Textura {
    #[inline]
    fn punto(&self, u: f32, v: f32) -> [u32; 4] {
        let x = ((u * self.w as f32) as i32).clamp(0, self.w as i32 - 1) as usize;
        let y = ((v * self.h as f32) as i32).clamp(0, self.h as i32 - 1) as usize;
        match &self.px {
            Pixeles::Alfa(p) => [p[y * self.w + x] as u32; 4],
            Pixeles::Color(p) => p[y * self.w + x].to_array().map(u32::from),
        }
    }
}

#[inline]
fn div255(x: u32) -> u32 {
    let x = x + 128;
    (x + (x >> 8)) >> 8
}
/// `s` lleva el color ya multiplicado por su opacidad.
#[inline]
fn mezclar(d: &mut u32, s: [u32; 4]) {
    let ia = 255 - s[3];
    let rb = (*d & 0xff00ff) * ia + 0x800080;
    let rb = ((rb + ((rb >> 8) & 0xff00ff)) >> 8) & 0xff00ff;
    let g = div255(((*d >> 8) & 255) * ia);
    *d = (((rb >> 16) + s[0]).min(255) << 16) | ((g + s[1]).min(255) << 8) | ((rb & 255) + s[2]).min(255);
}

#[derive(Default)]
pub struct Pintor {
    tex: HashMap<TextureId, Textura>,
}

impl Pintor {
    pub fn texturas(&mut self, d: &TexturesDelta) {
        for (id, l) in &d.set {
            l.iter().for_each(|x| self.poner(*id, x));
        }
    }
    pub fn soltar(&mut self, d: &TexturesDelta) {
        for id in &d.free {
            self.tex.remove(id);
        }
    }
    fn poner(&mut self, id: TextureId, d: &ImageDelta) {
        let ImageData::Color(im) = &d.image;
        let [w, h] = im.resolution();
        let letras = id == TextureId::default();
        let Some([x0, y0]) = d.pos else {
            let px = if letras { Pixeles::Alfa(im.pixels().iter().map(|c| c.a()).collect()) } else { Pixeles::Color(im.pixels().to_vec()) };
            self.tex.insert(id, Textura { w, h, px });
            return;
        };
        let Some(t) = self.tex.get_mut(&id) else { return };
        for y in 0..h {
            let (a, b) = ((y0 + y) * t.w + x0, y * w);
            match &mut t.px {
                Pixeles::Alfa(p) => p[a..a + w].iter_mut().zip(&im.pixels()[b..b + w]).for_each(|(p, c)| *p = c.a()),
                Pixeles::Color(p) => p[a..a + w].copy_from_slice(&im.pixels()[b..b + w]),
            }
        }
    }

    /// Pinta sobre `buf` (0x00RRGGBB) solo lo que cae dentro de `zona`.
    pub fn pintar(&self, buf: &mut [u32], ancho: usize, zona: Caja, prims: &[ClippedPrimitive], ppp: f32) {
        for p in prims {
            let r = p.clip_rect;
            let c = Caja::new((r.min.x * ppp).round() as i32, (r.min.y * ppp).round() as i32, (r.max.x * ppp).round() as i32, (r.max.y * ppp).round() as i32).cruce(zona);
            if c.vacia() {
                continue;
            }
            if let Primitive::Mesh(m) = &p.primitive {
                if let Some(t) = self.tex.get(&m.texture_id) {
                    malla(buf, ancho, c, m, t, ppp);
                }
            }
        }
    }
}

/// Zona que hay que repintar para pasar de lo que se dibujó antes a lo de ahora; `None` si hay que repintarlo todo.
pub fn cambios(antes: &[ClippedPrimitive], ahora: &[ClippedPrimitive], ppp: f32) -> Option<Caja> {
    if antes.len() != ahora.len() {
        return None;
    }
    let mut z = egui::Rect::NOTHING;
    for (a, b) in antes.iter().zip(ahora) {
        let (Primitive::Mesh(x), Primitive::Mesh(y)) = (&a.primitive, &b.primitive) else { return None };
        if a.clip_rect != b.clip_rect || x.texture_id != y.texture_id {
            return None;
        }
        // lo que coincide al principio y al final no se toca: solo cuentan los triángulos con algún punto del medio
        let (n, m) = (x.vertices.len(), y.vertices.len());
        let ini = x.vertices.iter().zip(&y.vertices).take_while(|(a, b)| a == b).count();
        if ini == n && n == m {
            if x.indices != y.indices {
                return None;
            }
            continue;
        }
        let fin = x.vertices[ini..].iter().rev().zip(y.vertices[ini..].iter().rev()).take_while(|(a, b)| a == b).count();
        let mut r = egui::Rect::NOTHING;
        for (m, hasta) in [(x, n - fin), (y, m - fin)] {
            // si el cambio cae justo entre dos puntos iguales, cuentan también los vecinos
            let medio = ini.saturating_sub(1)..hasta + 1;
            for t in m.indices.as_chunks::<3>().0.iter().filter(|t| t.iter().any(|i| medio.contains(&(*i as usize)))) {
                t.iter().for_each(|i| r.extend_with(m.vertices[*i as usize].pos));
            }
        }
        z = z.union(r.intersect(a.clip_rect));
    }
    if !z.is_positive() {
        return Some(Caja::default());
    }
    Some(Caja::new((z.min.x * ppp).floor() as i32 - 1, (z.min.y * ppp).floor() as i32 - 1, (z.max.x * ppp).ceil() as i32 + 1, (z.max.y * ppp).ceil() as i32 + 1))
}

fn malla(buf: &mut [u32], ancho: usize, c: Caja, m: &Mesh, t: &Textura, ppp: f32) {
    let v = |i: u32| &m.vertices[i as usize];
    let ix = &m.indices;
    let mut k = 0;
    while k + 3 <= ix.len() {
        // letras e imágenes: dos triángulos que forman un rectángulo recto de un solo color
        if k + 6 <= ix.len() {
            let a = ix[k];
            if ix[k..k + 6] == [a, a + 1, a + 2, a + 2, a + 1, a + 3] {
                let (p, q, r, s) = (v(a), v(a + 1), v(a + 2), v(a + 3));
                if p.pos.y == q.pos.y && p.pos.x == r.pos.x && s.pos.x == q.pos.x && s.pos.y == r.pos.y && p.color == q.color && p.color == r.color && p.color == s.color {
                    rectangulo(buf, ancho, c, p, s, t, ppp);
                    k += 6;
                    continue;
                }
            }
        }
        triangulo(buf, ancho, c, [v(ix[k]), v(ix[k + 1]), v(ix[k + 2])], t, ppp);
        k += 3;
    }
}

/// Primer punto cuyo centro queda en `x` o más allá.
#[inline]
fn borde(x: f32) -> i32 {
    (x - 0.5).ceil() as i32
}

fn liso(fila: &mut [u32], s: [u32; 4]) {
    if s[3] == 255 {
        fila.fill((s[0] << 16) | (s[1] << 8) | s[2]);
    } else if s != [0; 4] {
        fila.iter_mut().for_each(|d| mezclar(d, s));
    }
}
#[inline]
fn tenir(t: [u32; 4], c: [u32; 4]) -> [u32; 4] {
    [div255(t[0] * c[0]), div255(t[1] * c[1]), div255(t[2] * c[2]), div255(t[3] * c[3])]
}

fn rectangulo(buf: &mut [u32], ancho: usize, c: Caja, a: &Vertex, b: &Vertex, t: &Textura, ppp: f32) {
    let (x0, y0, x1, y1) = (a.pos.x * ppp, a.pos.y * ppp, b.pos.x * ppp, b.pos.y * ppp);
    let r = Caja::new(borde(x0), borde(y0), borde(x1), borde(y1)).cruce(c);
    if r.vacia() {
        return;
    }
    let col = a.color.to_array().map(u32::from);
    if a.uv == b.uv {
        let s = tenir(t.punto(a.uv.x, a.uv.y), col);
        for y in r.y0..r.y1 {
            let f = y as usize * ancho;
            liso(&mut buf[f + r.x0 as usize..f + r.x1 as usize], s);
        }
        return;
    }
    let (du, dv) = ((b.uv.x - a.uv.x) / (x1 - x0), (b.uv.y - a.uv.y) / (y1 - y0));
    for y in r.y0..r.y1 {
        let v = a.uv.y + (y as f32 + 0.5 - y0) * dv;
        let f = y as usize * ancho;
        for x in r.x0..r.x1 {
            let p = t.punto(a.uv.x + (x as f32 + 0.5 - x0) * du, v);
            if p[3] != 0 {
                mezclar(&mut buf[f + x as usize], tenir(p, col));
            }
        }
    }
}

fn triangulo(buf: &mut [u32], ancho: usize, c: Caja, v: [&Vertex; 3], t: &Textura, ppp: f32) {
    let p = v.map(|v| (v.pos.x * ppp, v.pos.y * ppp));
    let y0 = borde(p[0].1.min(p[1].1).min(p[2].1)).max(c.y0);
    let y1 = borde(p[0].1.max(p[1].1).max(p[2].1)).min(c.y1);
    if y0 >= y1 {
        return;
    }
    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
    if area == 0.0 || !area.is_finite() {
        return;
    }
    // los extremos siempre en el mismo orden: dos triángulos que comparten un lado calculan la misma línea y no dejan huecos ni se pisan
    let lado = |a: (f32, f32), b: (f32, f32)| if (a.1, a.0) <= (b.1, b.0) { (a, b) } else { (b, a) };
    let lados = [lado(p[0], p[1]), lado(p[1], p[2]), lado(p[2], p[0])];
    let mismo_uv = v[0].uv == v[1].uv && v[0].uv == v[2].uv;
    let fijo = (mismo_uv && v[0].color == v[1].color && v[0].color == v[2].color).then(|| tenir(t.punto(v[0].uv.x, v[0].uv.y), v[0].color.to_array().map(u32::from)));
    if fijo == Some([0; 4]) {
        return;
    }
    // cada valor (color y posición en la imagen) cambia de forma lineal: valor en el origen y cuánto sube por punto
    let plano = |f: &dyn Fn(&Vertex) -> f32| {
        let (a, b, d) = (f(v[0]), f(v[1]), f(v[2]));
        let dx = ((b - a) * (p[2].1 - p[0].1) - (d - a) * (p[1].1 - p[0].1)) / area;
        let dy = ((d - a) * (p[1].0 - p[0].0) - (b - a) * (p[2].0 - p[0].0)) / area;
        (a - dx * p[0].0 - dy * p[0].1, dx, dy)
    };
    let planos = if fijo.is_none() { [0, 1, 2, 3].map(|i| plano(&|v: &Vertex| v.color.to_array()[i] as f32)) } else { [(0.0, 0.0, 0.0); 4] };
    let uv = if mismo_uv { None } else { Some((plano(&|v| v.uv.x), plano(&|v| v.uv.y))) };
    let base = if mismo_uv { t.punto(v[0].uv.x, v[0].uv.y) } else { [255; 4] };
    for y in y0..y1 {
        let yc = y as f32 + 0.5;
        let (mut xi, mut xd) = (f32::MAX, f32::MIN);
        for (a, b) in &lados {
            if a.1 <= yc && yc < b.1 {
                let x = a.0 + (yc - a.1) * (b.0 - a.0) / (b.1 - a.1);
                xi = xi.min(x);
                xd = xd.max(x);
            }
        }
        if xi >= xd {
            continue;
        }
        let (x0, x1) = (borde(xi).max(c.x0), borde(xd).min(c.x1));
        if x0 >= x1 {
            continue;
        }
        let f = y as usize * ancho;
        let fila = &mut buf[f + x0 as usize..f + x1 as usize];
        if let Some(s) = fijo {
            liso(fila, s);
            continue;
        }
        let xc = x0 as f32 + 0.5;
        let mut col = planos.map(|q| q.0 + q.1 * xc + q.2 * yc);
        for (i, d) in fila.iter_mut().enumerate() {
            let s = col.map(|x| x.clamp(0.0, 255.0) as u32);
            let tx = match &uv {
                Some((pu, pv)) => {
                    let x = xc + i as f32;
                    t.punto(pu.0 + pu.1 * x + pu.2 * yc, pv.0 + pv.1 * x + pv.2 * yc)
                }
                None => base,
            };
            let s = tenir(tx, s);
            if s != [0; 4] {
                mezclar(d, s);
            }
            for (a, q) in col.iter_mut().zip(&planos) {
                *a += q.1;
            }
        }
    }
}

/// Filtros de color para daltonismo, sobre la imagen ya pintada.
pub fn filtrar(buf: &mut [u32], ancho: usize, z: Caja, filtro: &str) {
    let m: [[i32; 3]; 3] = match filtro.split(' ').next().unwrap_or("") {
        "Protanopia" => [[145, 111, 0], [143, 113, 0], [0, 62, 194]],
        "Deuteranopia" => [[160, 96, 0], [179, 77, 0], [0, 77, 179]],
        "Tritanopia" => [[243, 13, 0], [0, 111, 145], [0, 122, 134]],
        "Escala" => [[54, 183, 19]; 3],
        _ => return,
    };
    for y in z.y0..z.y1 {
        let f = y as usize * ancho;
        for d in &mut buf[f + z.x0 as usize..f + z.x1 as usize] {
            let c = [(*d >> 16 & 255) as i32, (*d >> 8 & 255) as i32, (*d & 255) as i32];
            let o = m.map(|r| ((r[0] * c[0] + r[1] * c[1] + r[2] * c[2]) >> 8).clamp(0, 255) as u32);
            *d = o[0] << 16 | o[1] << 8 | o[2];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Rect};

    fn blanca() -> Textura {
        Textura { w: 1, h: 1, px: Pixeles::Alfa(vec![255]) }
    }
    fn ver(x: f32, y: f32, c: Color32) -> Vertex {
        Vertex { pos: pos2(x, y), uv: pos2(0.0, 0.0), color: c }
    }

    #[test]
    fn repintar_solo_lo_que_cambia_da_lo_mismo() {
        let (w, h) = (400usize, 300usize);
        let todo = Caja::new(0, 0, w as i32, h as i32);
        let ctx = egui::Context::default();
        let mut p = Pintor::default();
        let mut antes: Option<Vec<ClippedPrimitive>> = None;
        let mut a = vec![0u32; w * h];
        let mut parciales = 0;
        for n in 0..24 {
            let ent = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(w as f32, h as f32))), ..Default::default() };
            let sal = ctx.run_ui(ent, |ui| {
                ui.painter().rect_filled(Rect::from_min_size(pos2(20.0, 20.0), egui::vec2(90.0, 30.0)), 8.0, Color32::from_rgba_unmultiplied(90, 90, 200, 120));
                ui.label("fijo");
                ui.label(["uno", "dos cosas", "", "tres"][n % 4]);
                for i in 0..5 {
                    let c = if i == n % 6 { Color32::GREEN } else { Color32::from_rgba_unmultiplied(200, 60, 60, 90) };
                    ui.painter().rect_filled(Rect::from_min_size(pos2(30.0 + 60.0 * i as f32, 120.3), egui::vec2(50.0, 40.0)), 12.0, c);
                }
                if n % 5 == 0 {
                    ui.painter().circle_filled(pos2(300.0, 250.0), 20.0, Color32::from_rgba_unmultiplied(255, 255, 0, 99));
                }
                ui.label("al final");
            });
            let nuevas = !sal.textures_delta.is_empty();
            p.texturas(&sal.textures_delta);
            let ahora = ctx.tessellate(sal.shapes, 1.0);
            let z = antes.as_ref().filter(|_| !nuevas).and_then(|x| cambios(x, &ahora, 1.0)).unwrap_or(todo).cruce(todo);
            parciales += (z != todo) as usize;
            for y in z.y0..z.y1 {
                a[y as usize * w + z.x0 as usize..y as usize * w + z.x1 as usize].fill(0x102030);
            }
            p.pintar(&mut a, w, z, &ahora, 1.0);
            let mut b = vec![0x102030u32; w * h];
            p.pintar(&mut b, w, todo, &ahora, 1.0);
            assert!(a == b, "paso {n}: {z:?}");
            antes = Some(ahora);
        }
        assert!(parciales > 15);
    }
    #[test]
    fn dos_triangulos_no_se_pisan_ni_dejan_huecos() {
        // con medio color, pisarse daría un tono más claro y un hueco dejaría negro
        let c = Color32::from_rgba_premultiplied(100, 100, 100, 100);
        for giro in 0..40 {
            let a = giro as f32 * 0.157;
            let e: Vec<_> = (0..4).map(|i| { let g = a + i as f32 * std::f32::consts::FRAC_PI_2; ver(32.0 + 60.0 * g.cos(), 32.0 + 60.0 * g.sin(), c) }).collect();
            let mut b = vec![0u32; 64 * 64];
            let z = Caja::new(12, 12, 52, 52);
            triangulo(&mut b, 64, z, [&e[0], &e[1], &e[2]], &blanca(), 1.0);
            triangulo(&mut b, 64, z, [&e[0], &e[2], &e[3]], &blanca(), 1.0);
            for y in 12..52 {
                for x in 12..52 {
                    assert_eq!(b[y * 64 + x], 0x646464, "giro {giro} en {x},{y}");
                }
            }
            assert!(b[..12 * 64].iter().all(|p| *p == 0), "no pinta fuera de la zona");
        }
    }
    #[test]
    fn mezcla_exacta_en_los_extremos() {
        for d0 in [0u32, 0xffffff, 0x123456] {
            let mut d = d0;
            mezclar(&mut d, [0; 4]);
            assert_eq!(d, d0);
            mezclar(&mut d, [1, 2, 3, 255]);
            assert_eq!(d, 0x010203);
        }
    }
    #[test]
    fn lo_que_se_sale_de_la_ventana_no_falla() {
        let mut p = Pintor::default();
        p.tex.insert(TextureId::default(), blanca());
        let mut m = Mesh::default();
        m.add_colored_rect(Rect::from_min_max(pos2(-50.0, -50.0), pos2(900.0, 900.0)), Color32::RED);
        m.vertices[1].color = Color32::BLUE;
        let x = ClippedPrimitive { clip_rect: Rect::EVERYTHING, primitive: Primitive::Mesh(m) };
        let mut b = vec![0u32; 20 * 10];
        p.pintar(&mut b, 20, Caja::new(0, 0, 20, 10), &[x], 1.5);
        assert!(b.iter().all(|x| *x != 0));
    }
}
