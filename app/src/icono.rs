//! Iconos de línea: lee los trazos SVG de `iconos/iconos.txt` y los dibuja una vez por tamaño en una textura blanca que luego se tiñe.
use egui::{Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions};
use std::cell::RefCell;
use std::collections::HashMap;

const DATOS: &str = include_str!("../iconos/iconos.txt");
type P = (f32, f32);

struct Trazo {
    puntos: Vec<P>,
}
struct Forma {
    trazos: Vec<Trazo>,
    grosor: f32,
    relleno: f32,
}

fn atributo<'a>(e: &'a str, k: &str) -> Option<&'a str> {
    let i = e.match_indices(k).find(|(i, _)| e[..*i].ends_with(' ') && e[i + k.len()..].starts_with("=\""))?.0 + k.len() + 2;
    Some(&e[i..i + e[i..].find('"')?])
}

/// Números de un trazo SVG, que pueden ir pegados: `-.5.3-1`.
struct Lector<'a>(&'a [u8], usize);
impl Lector<'_> {
    fn huecos(&mut self) {
        while self.1 < self.0.len() && (self.0[self.1] == b' ' || self.0[self.1] == b',') {
            self.1 += 1;
        }
    }
    fn hay_numero(&mut self) -> bool {
        self.huecos();
        self.0.get(self.1).is_some_and(|c| c.is_ascii_digit() || b"-.+".contains(c))
    }
    fn n(&mut self) -> f32 {
        self.huecos();
        let a = self.1;
        let mut punto = false;
        while let Some(&c) = self.0.get(self.1) {
            match c {
                b'0'..=b'9' => {}
                b'-' | b'+' if self.1 == a => {}
                b'.' if !punto => punto = true,
                _ => break,
            }
            self.1 += 1;
        }
        if self.1 == a {
            self.1 += 1;
            return 0.0;
        }
        std::str::from_utf8(&self.0[a..self.1]).ok().and_then(|s| s.parse().ok()).unwrap_or(0.0)
    }
    /// Los indicadores de un arco son un solo dígito, a veces pegado al siguiente número.
    fn indicador(&mut self) -> bool {
        self.huecos();
        self.1 += 1;
        self.0.get(self.1 - 1) == Some(&b'1')
    }
}

fn curva(v: &mut Vec<P>, a: P, b: P, c: P, d: P) {
    for i in 1..=12 {
        let t = i as f32 / 12.0;
        let u = 1.0 - t;
        let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        v.push((f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1)));
    }
}
#[allow(clippy::too_many_arguments)] // los mismos datos que la orden «A» de un trazado SVG
fn arco(v: &mut Vec<P>, a: P, mut rx: f32, mut ry: f32, giro: f32, grande: bool, sentido: bool, b: P) {
    if rx == 0.0 || ry == 0.0 || a == b {
        v.push(b);
        return;
    }
    let (s, c) = giro.to_radians().sin_cos();
    let (dx, dy) = ((a.0 - b.0) / 2.0, (a.1 - b.1) / 2.0);
    let (x, y) = (c * dx + s * dy, c * dy - s * dx);
    let l = (x / rx).powi(2) + (y / ry).powi(2);
    if l > 1.0 {
        rx *= l.sqrt();
        ry *= l.sqrt();
    }
    let den = (rx * y).powi(2) + (ry * x).powi(2);
    let k = (((rx * ry).powi(2) - den).max(0.0) / den).sqrt() * if grande == sentido { -1.0 } else { 1.0 };
    let (cx1, cy1) = (k * rx * y / ry, -k * ry * x / rx);
    let (cx, cy) = (c * cx1 - s * cy1 + (a.0 + b.0) / 2.0, s * cx1 + c * cy1 + (a.1 + b.1) / 2.0);
    let t0 = ((y - cy1) / ry).atan2((x - cx1) / rx);
    let mut dt = ((-y - cy1) / ry).atan2((-x - cx1) / rx) - t0;
    let vuelta = std::f32::consts::TAU;
    if sentido && dt < 0.0 {
        dt += vuelta;
    } else if !sentido && dt > 0.0 {
        dt -= vuelta;
    }
    let n = (dt.abs() * 6.0).ceil().max(2.0) as i32;
    for i in 1..=n {
        let t = t0 + dt * i as f32 / n as f32;
        let (x, y) = (rx * t.cos(), ry * t.sin());
        v.push((cx + c * x - s * y, cy + s * x + c * y));
    }
}

fn camino(d: &str) -> Vec<Trazo> {
    let mut l = Lector(d.as_bytes(), 0);
    let mut o: Vec<Trazo> = vec![];
    let (mut p, mut ini, mut ctrl) = ((0.0, 0.0), (0.0, 0.0), None::<P>);
    let mut cmd = b'M';
    loop {
        l.huecos();
        let Some(&c) = l.0.get(l.1) else { break };
        if c.is_ascii_alphabetic() {
            cmd = c;
            l.1 += 1;
        } else if !l.hay_numero() {
            break;
        }
        let rel = cmd.is_ascii_lowercase();
        let b = if rel { p } else { (0.0, 0.0) };
        let antes = ctrl.take();
        let quiere_punto = !cmd.eq_ignore_ascii_case(&b'M');
        if quiere_punto && o.is_empty() {
            break;
        }
        if quiere_punto && !cmd.eq_ignore_ascii_case(&b'Z') && o.last().is_some_and(|t| t.puntos.is_empty()) {
            o.last_mut().unwrap().puntos.push(p);
        }
        match cmd.to_ascii_uppercase() {
            b'M' => {
                p = (b.0 + l.n(), b.1 + l.n());
                ini = p;
                o.push(Trazo { puntos: vec![p] });
                cmd = if rel { b'l' } else { b'L' };
                continue;
            }
            b'Z' => {
                p = ini;
                o.last_mut().unwrap().puntos.push(p);
                o.push(Trazo { puntos: vec![] });
                // tras cerrar solo puede venir otra orden
                if l.hay_numero() {
                    break;
                }
                continue;
            }
            b'L' => p = (b.0 + l.n(), b.1 + l.n()),
            b'H' => p.0 = b.0 + l.n(),
            b'V' => p.1 = b.1 + l.n(),
            k @ (b'C' | b'S') => {
                let c1 = if k == b'C' { (b.0 + l.n(), b.1 + l.n()) } else { antes.map_or(p, |a| (2.0 * p.0 - a.0, 2.0 * p.1 - a.1)) };
                let c2 = (b.0 + l.n(), b.1 + l.n());
                let q = (b.0 + l.n(), b.1 + l.n());
                curva(&mut o.last_mut().unwrap().puntos, p, c1, c2, q);
                ctrl = Some(c2);
                p = q;
                continue;
            }
            b'A' => {
                let (rx, ry, g) = (l.n(), l.n(), l.n());
                let (gr, se) = (l.indicador(), l.indicador());
                let q = (b.0 + l.n(), b.1 + l.n());
                arco(&mut o.last_mut().unwrap().puntos, p, rx, ry, g, gr, se, q);
                p = q;
                continue;
            }
            _ => break,
        }
        o.last_mut().unwrap().puntos.push(p);
    }
    o.retain(|t| t.puntos.len() > 1);
    o
}
fn elipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Trazo> {
    vec![Trazo { puntos: (0..=40).map(|i| { let a = i as f32 / 40.0 * std::f32::consts::TAU; (cx + rx * a.cos(), cy + ry * a.sin()) }).collect() }]
}

fn formas(nombre: &str) -> Vec<Forma> {
    let Some(x) = DATOS.lines().find_map(|l| l.split_once('|').filter(|(n, _)| *n == nombre)) else { return vec![] };
    let marca = nombre.starts_with("b-");
    x.1.split('<').filter(|e| e.contains(' ')).map(|e| {
        let n = |k: &str| atributo(e, k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        let mut t = if e.starts_with("path") {
            camino(atributo(e, "d").unwrap_or(""))
        } else if e.starts_with("circle") {
            elipse(n("cx"), n("cy"), n("r"), n("r"))
        } else if e.starts_with("ellipse") {
            elipse(n("cx"), n("cy"), n("rx"), n("ry"))
        } else {
            let (x, y, w, h, r) = (n("x"), n("y"), n("width"), n("height"), n("rx"));
            camino(&format!("M{} {}h{}a{r} {r} 0 0 1 {r} {r}v{}a{r} {r} 0 0 1 -{r} {r}h-{}a{r} {r} 0 0 1 -{r} -{r}v-{}a{r} {r} 0 0 1 {r} -{r}z", x + r, y, w - 2.0 * r, h - 2.0 * r, w - 2.0 * r, h - 2.0 * r))
        };
        if let Some(g) = atributo(e, "transform").and_then(|t| t.strip_prefix("rotate(")?.split(' ').next()?.parse::<f32>().ok()) {
            let (s, c) = g.to_radians().sin_cos();
            for p in t.iter_mut().flat_map(|t| &mut t.puntos) {
                let (x, y) = (p.0 - 12.0, p.1 - 12.0);
                *p = (12.0 + x * c - y * s, 12.0 + x * s + y * c);
            }
        }
        let relleno = if atributo(e, "fill") == Some("currentColor") { atributo(e, "fill-opacity").and_then(|v| v.parse().ok()).unwrap_or(1.0) } else { 0.0 };
        Forma { trazos: t, grosor: if marca { 0.0 } else if nombre == "i-down" { 2.4 } else { 1.75 }, relleno }
    }).collect()
}

fn distancia(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}
/// Regla «nonzero» de SVG: cuántas vueltas da el contorno alrededor del punto.
fn dentro(t: &[Trazo], p: P) -> bool {
    let mut n = 0;
    for z in t {
        let v = &z.puntos;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            if (a.1 <= p.1) != (b.1 <= p.1) && a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) > p.0 {
                n += if a.1 < b.1 { 1 } else { -1 };
            }
        }
    }
    n != 0
}
fn dibujar(nombre: &str, lado: usize) -> ColorImage {
    let f = formas(nombre);
    let e = 24.0 / lado as f32;
    let px = (0..lado * lado).map(|i| {
        let p = (((i % lado) as f32 + 0.5) * e, ((i / lado) as f32 + 0.5) * e);
        let mut a = 0.0f32;
        for f in &f {
            if f.relleno > 0.0 {
                let k = (0..16).filter(|k| dentro(&f.trazos, (p.0 + ((k % 4) as f32 - 1.5) * e / 4.0, p.1 + ((k / 4) as f32 - 1.5) * e / 4.0))).count();
                a = a.max(k as f32 / 16.0 * f.relleno);
            }
            if f.grosor > 0.0 {
                let d = f.trazos.iter().flat_map(|t| t.puntos.windows(2)).map(|w| distancia(p, w[0], w[1])).fold(f32::MAX, f32::min);
                a = a.max(((f.grosor / 2.0 - d) / e + 0.5).clamp(0.0, 1.0));
            }
        }
        Color32::from_white_alpha((a * 255.0) as u8)
    }).collect();
    ColorImage::new([lado, lado], px)
}

thread_local!(static HECHOS: RefCell<HashMap<(&'static str, usize), TextureHandle>> = RefCell::default());

/// Nombre fijo del icono que llega como texto (por ejemplo, el de una instancia).
pub fn conocido(n: &str) -> Option<&'static str> {
    DATOS.lines().filter_map(|l| l.split('|').next()).find(|x| *x == n || x.strip_prefix("i-").unwrap_or(x) == n)
}
pub fn pintar(p: &Painter, centro: Pos2, lado: f32, nombre: &str, color: Color32) {
    let Some(n) = conocido(nombre) else { return };
    let ctx: &Context = p.ctx();
    let e = ctx.pixels_per_point();
    let px = ((lado * e).round() as usize).clamp(6, 160);
    let id = HECHOS.with(|h| h.borrow_mut().entry((n, px)).or_insert_with(|| ctx.load_texture(n, dibujar(n, px), TextureOptions::NEAREST)).id());
    let min = ((centro.to_vec2() * e - egui::Vec2::splat(px as f32 / 2.0)).round() / e).to_pos2();
    p.image(id, Rect::from_min_size(min, egui::Vec2::splat(px as f32 / e)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), color);
}
/// Libera las texturas (al cambiar la escala de la pantalla dejan de valer).
pub fn olvidar() {
    HECHOS.with(|h| h.borrow_mut().clear());
}

/// El planeta con anillo de Nova.
pub fn logo(p: &Painter, c: Pos2, lado: f32, ac: Color32) {
    use egui::{Shape, Stroke};
    let e = lado / 120.0;
    let (s, k) = (-18f32).to_radians().sin_cos();
    let anillo = |a0: f32, a1: f32| -> Vec<Pos2> {
        (0..=32).map(|i| { let a = a0 + (a1 - a0) * i as f32 / 32.0; let (x, y) = (54.0 * a.cos(), 14.0 * a.sin()); c + egui::vec2(x * k - y * s, x * s + y * k) * e }).collect()
    };
    let pi = std::f32::consts::PI;
    p.add(Shape::line(anillo(pi, 2.0 * pi), Stroke::new(5.0 * e, ac.gamma_multiply(0.85))));
    p.circle(c, 28.0 * e, Color32::BLACK, Stroke::new(2.6 * e, ac));
    p.add(Shape::line(anillo(0.0, pi), Stroke::new(5.5 * e, ac)));
    p.circle_filled(c + egui::vec2(38.0, -49.0) * e, 4.0 * e, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn todos_los_iconos_se_dibujan() {
        for l in DATOS.lines() {
            let n = l.split('|').next().unwrap();
            let im = dibujar(n, 24);
            let pintados = im.pixels().iter().filter(|c| c.a() > 120).count();
            assert!((12..430).contains(&pintados), "{n}: {pintados}");
            assert!(formas(n).iter().flat_map(|f| &f.trazos).flat_map(|t| &t.puntos).all(|p| (-0.5..24.5).contains(&p.0) && (-0.5..24.5).contains(&p.1)), "{n} se sale");
        }
    }
    #[test]
    fn numeros_pegados_e_indicadores() {
        let t = camino("M4 7a4 4 0 01-8 0l.5.5-1-.25z");
        let v = &t[0].puntos;
        assert_eq!(v[0], (4.0, 7.0));
        assert!(v.iter().any(|p| (p.0 + 4.0).abs() < 1e-3 && (p.1 - 7.0).abs() < 1e-3));
        assert_eq!(*v.last().unwrap(), (4.0, 7.0));
    }
}
