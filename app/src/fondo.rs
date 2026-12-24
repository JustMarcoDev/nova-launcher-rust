//! Fondo: estrellas y agujero negro. Lo que no cambia entre fotogramas (qué punto del disco cae en cada píxel) se calcula una vez;
//! al girar solo se leen tablas y solo se repinta la zona del disco.
use crate::pintor::Caja;
use std::f32::consts::TAU;

const ANG: usize = 1024;
const RAD: usize = 96;
const R0: f32 = 1.35;
const R1: f32 = 6.35;
/// Lo aplastado que se ve el disco.
const SQ: f32 = 0.18;
const HALO: usize = 512;
const FUERA: u16 = u16::MAX;
/// Tramado: reparte el error de redondeo para que los degradados oscuros no hagan escalones.
const TRAMA: [[u32; 4]; 4] = [[0, 32, 8, 40], [48, 16, 56, 24], [12, 44, 4, 36], [60, 28, 52, 20]];

#[derive(Clone, PartialEq, Default)]
pub struct Aspecto {
    pub fondo: [u8; 3],
    pub tono: f32,
    pub sat: f32,
    pub cx: f32,
    pub cy: f32,
    /// Radio del agujero en píxeles.
    pub r: f32,
    pub alfa: f32,
    pub inclinacion: f32,
    pub estrellas: u32,
    pub lente: bool,
    pub resplandor: bool,
    pub particulas: u32,
}

struct Particula {
    r: f32,
    a: f32,
    z: f32,
    v: f32,
}

#[derive(Default)]
pub struct Fondo {
    asp: Aspecto,
    w: usize,
    h: usize,
    caja: Caja,
    /// Por píxel de la caja: ángulo y anillo del disco (`FUERA` si no hay disco).
    mapa: Vec<(u16, u16)>,
    /// Lo que no se mueve de la caja (halo, borde y estrellas), con el tramado ya sumado.
    quieto: Vec<[u16; 3]>,
    vetas: Vec<u8>,
    color: Vec<[u32; 3]>,
    halo: Vec<[u32; 3]>,
    cielo: Vec<(u32, u8)>,
    part: Vec<Particula>,
    giro: f32,
}

/// Azar repetible: las estrellas salen siempre en el mismo sitio.
struct Azar(u32);
impl Azar {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.0
    }
}

pub fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [f(0.0), f(8.0), f(4.0)]
}
/// Valor entre paradas (posición, valor).
fn tramo(p: &[(f32, f32)], x: f32) -> f32 {
    for w in p.windows(2) {
        if x <= w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * ((x - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0);
        }
    }
    p.last().map_or(0.0, |x| x.1)
}
/// Color en 1/64 de tono, listo para sumar.
fn sumable(c: [f32; 3], a: f32) -> [u32; 3] {
    c.map(|x| (x * a * 255.0 * 64.0) as u32)
}

/// Color del cielo en un punto, sin disco ni estrellas.
struct Pincel<'a> {
    a: &'a Aspecto,
    base: [u32; 3],
    plano: u32,
    visible: bool,
    rmax: f32,
    s: f32,
    c: f32,
    anillo: [f32; 3],
    arco: [f32; 3],
}
impl<'a> Pincel<'a> {
    fn nuevo(a: &'a Aspecto) -> Self {
        let (s, c) = a.inclinacion.to_radians().sin_cos();
        Self {
            a, s, c,
            base: a.fondo.map(|x| x as u32 * 64),
            plano: (a.fondo[0] as u32) << 16 | (a.fondo[1] as u32) << 8 | a.fondo[2] as u32,
            visible: a.alfa > 0.02 && a.r >= 2.0,
            rmax: a.r * 7.5,
            anillo: hsl(a.tono + 6.0, a.sat, 0.92),
            arco: hsl(a.tono + 4.0, a.sat, 0.8),
        }
    }
    fn dentro(&self, x: i32, y: i32) -> bool {
        self.a.alfa > 0.02 && (x as f32 - self.a.cx).hypot(y as f32 - self.a.cy) < self.a.r * 1.02
    }
    fn fila(&self, halo: &[[u32; 3]], fila: &mut [u32], x0: i32, y: i32) {
        let dy = y as f32 + 0.5 - self.a.cy;
        if !self.visible || dy.abs() >= self.rmax {
            return fila.fill(self.plano);
        }
        let medio = (self.rmax * self.rmax - dy * dy).sqrt();
        let (xi, xd) = ((self.a.cx - medio) as i32, (self.a.cx + medio) as i32);
        for (i, d) in fila.iter_mut().enumerate() {
            let x = x0 + i as i32;
            *d = if x < xi || x > xd { self.plano } else {
                let t = TRAMA[(y & 3) as usize][(x & 3) as usize];
                let o = self.fijo(halo, x, y).map(|c| ((c + t) >> 6).min(255));
                o[0] << 16 | o[1] << 8 | o[2]
            };
        }
    }
    fn fijo(&self, halo: &[[u32; 3]], x: i32, y: i32) -> [u32; 3] {
        let (a, base) = (self.a, self.base);
        let (dx, dy) = (x as f32 + 0.5 - a.cx, y as f32 + 0.5 - a.cy);
        let q = (dx * dx + dy * dy).sqrt() / a.r;
        let mut col = if q < 1.0 {
            let q = 1.0 - a.alfa.min(1.0);
            base.map(|b| (b as f32 * q) as u32)
        } else {
            let h = halo[((q / 7.5 * HALO as f32) as usize).min(HALO - 1)];
            [base[0] + h[0], base[1] + h[1], base[2] + h[2]]
        };
        if q < 2.0 && q > 0.93 {
            // luz curvada sobre el agujero (más fuerte por detrás) y el borde fino
            let detras = dy * self.c - dx * self.s < 0.0;
            let g = if q < 0.985 { 0.0 } else { tramo(&[(0.0, 0.95), (0.1, 0.7), (0.35, 0.36), (1.0, 0.0)], (q - 0.98) / if detras { 0.97 } else { 0.52 }) * if detras { 1.0 } else { 0.35 } };
            let e = (1.0 - ((q - 1.0) * a.r).abs() / 1.6).max(0.0) * 0.95 + (1.0 - ((q - 1.0) * a.r).abs() / 6.0).max(0.0) * 0.2;
            for (c, (arco, anillo)) in col.iter_mut().zip(self.arco.iter().zip(&self.anillo)) {
                *c += ((arco * g * 0.75 + anillo * e) * a.alfa * 16320.0) as u32;
            }
        }
        col
    }
}

impl Fondo {
    /// Deja listas las tablas para este tamaño y aspecto. Devuelve si ha cambiado algo.
    pub fn preparar(&mut self, w: usize, h: usize, asp: Aspecto) -> bool {
        if self.w == w && self.h == h && self.asp == asp {
            return false;
        }
        if self.vetas.is_empty() {
            self.hacer_vetas();
        }
        (self.w, self.h) = (w, h);
        self.asp = asp;
        let a = &self.asp;
        self.color = (0..RAD).map(|i| {
            let f = (R0 + (R1 - R0) * i as f32 / (RAD - 1) as f32) / R1;
            let luz = tramo(&[(0.212, 0.96), (0.3, 0.72), (0.5, 0.52), (1.0, 0.4)], f);
            let op = tramo(&[(0.2125, 0.0), (0.225, 0.95), (0.3, 0.72), (0.5, 0.38), (1.0, 0.0)], f);
            sumable(hsl(a.tono - 14.0 * f, a.sat, luz), op * a.alfa)
        }).collect();
        // brillo que rodea el agujero, según la distancia al centro
        let br = if a.resplandor { 1.0 } else { 0.35 };
        self.halo = (0..HALO).map(|i| {
            let d = i as f32 / (HALO - 1) as f32 * 7.5;
            let x = tramo(&[(0.9, 0.26), (3.5, 0.07), (7.5, 0.0)], d);
            sumable(hsl(a.tono - 6.0, a.sat, 0.5), x * a.alfa * br)
        }).collect();
        self.hacer_cielo();
        self.hacer_mapa();
        self.hacer_quieto();
        let n = if self.asp.alfa > 0.5 { self.asp.particulas as usize } else { 0 };
        let mut z = Azar(77);
        self.part = (0..n).map(|_| Particula { r: 1.4 + z.f().powf(1.6) * 4.9, a: z.f() * TAU, z: z.f() - 0.5, v: z.f() * 0.6 + 0.7 }).collect();
        true
    }

    /// Vetas de gas: arcos finos de distinto brillo.
    fn hacer_vetas(&mut self) {
        let mut z = Azar(4242);
        let mut v = vec![70.0f32; ANG * RAD];
        for _ in 0..900 {
            let r = (z.f() * RAD as f32) as usize;
            let (a0, largo, b) = ((z.f() * ANG as f32) as usize, 40 + (z.f() * 380.0) as usize, 20.0 + z.f() * 90.0);
            for k in 0..largo {
                let s = (k as f32 / largo as f32 * std::f32::consts::PI).sin();
                v[r * ANG + (a0 + k) % ANG] += b * s;
                if r + 1 < RAD {
                    v[(r + 1) * ANG + (a0 + k) % ANG] += b * s * 0.5;
                }
            }
        }
        self.vetas = v.into_iter().map(|x| x.min(255.0) as u8).collect();
    }

    fn hacer_cielo(&mut self) {
        let a = &self.asp;
        let mut z = Azar(2026);
        let te = a.r * 1.7;
        let mut l = Vec::with_capacity(a.estrellas as usize);
        for _ in 0..a.estrellas {
            let (mut x, mut y, b) = (z.f() * self.w as f32, z.f() * self.h as f32, z.f());
            if a.lente && a.alfa > 0.02 {
                // la luz se curva: cerca del agujero las estrellas se ven más lejos de él
                let (dx, dy) = (x - a.cx, y - a.cy);
                let d = dx.hypot(dy).max(1.0);
                if d < a.r * 14.0 {
                    let e = (d + (d * d + 4.0 * te * te).sqrt()) / 2.0;
                    (x, y) = (a.cx + dx / d * e, a.cy + dy / d * e);
                }
            }
            if x >= 0.0 && y >= 0.0 && (x as usize) < self.w && (y as usize) < self.h {
                l.push(((y as usize * self.w + x as usize) as u32, (30.0 + b * b * 130.0 * (0.5 + 0.5 * a.alfa)) as u8));
            }
        }
        l.sort_unstable();
        self.cielo = l;
    }

    fn hacer_mapa(&mut self) {
        let a = &self.asp;
        self.mapa.clear();
        if a.alfa <= 0.02 || a.r < 2.0 {
            self.caja = Caja::default();
            self.mapa.shrink_to_fit();
            return;
        }
        let (s, c) = a.inclinacion.to_radians().sin_cos();
        let m = R1 * a.r;
        let (ax, ay) = ((m * c).hypot(m * SQ * s), (m * s).hypot(m * SQ * c).max(a.r * 2.0));
        self.caja = Caja::new((a.cx - ax) as i32 - 2, (a.cy - ay) as i32 - 2, (a.cx + ax) as i32 + 3, (a.cy + ay) as i32 + 3).cruce(Caja::new(0, 0, self.w as i32, self.h as i32));
        if self.caja.vacia() {
            self.caja = Caja::default();
            return;
        }
        let k = self.caja;
        self.mapa.reserve_exact(((k.x1 - k.x0) * (k.y1 - k.y0)) as usize);
        for y in k.y0..k.y1 {
            for x in k.x0..k.x1 {
                let (dx, dy) = (x as f32 + 0.5 - a.cx, y as f32 + 0.5 - a.cy);
                let (u, v) = (dx * c + dy * s, (dy * c - dx * s) / SQ);
                let r = u.hypot(v) / a.r;
                // la mitad de atrás queda tapada por el agujero
                let tapado = v < 0.0 && dx.hypot(dy) < a.r;
                self.mapa.push(if !(R0..R1).contains(&r) || tapado {
                    (0, FUERA)
                } else {
                    (((v.atan2(u) / TAU).rem_euclid(1.0) * ANG as f32) as u16, ((r - R0) / (R1 - R0) * (RAD - 1) as f32) as u16)
                });
            }
        }
    }

    /// Zona que cambia al girar el disco.
    pub fn zona(&self) -> Caja {
        self.caja
    }
    /// `k`: fotogramas de 1/60 s que han pasado, por la velocidad elegida.
    pub fn girar(&mut self, k: f32) {
        self.giro = (self.giro + 0.0065 * k) % (TAU * 400.0);
        for p in &mut self.part {
            p.a = (p.a + p.v * 0.02 / p.r.powf(1.4) * k) % TAU;
        }
    }

    fn hacer_quieto(&mut self) {
        let (k, p) = (self.caja, Pincel::nuevo(&self.asp));
        self.quieto.clear();
        self.quieto.reserve_exact(self.mapa.len());
        let mut q = std::mem::take(&mut self.quieto);
        for y in k.y0..k.y1 {
            for x in k.x0..k.x1 {
                let t = TRAMA[(y & 3) as usize][(x & 3) as usize];
                q.push(p.fijo(&self.halo, x, y).map(|c| (c.min(16320) + t) as u16));
            }
        }
        let w = self.w as i32;
        for (i, b) in &self.cielo {
            let (x, y) = (*i as i32 % w, *i as i32 / w);
            if x >= k.x0 && x < k.x1 && y >= k.y0 && y < k.y1 && !p.dentro(x, y) {
                q[((y - k.y0) * (k.x1 - k.x0) + x - k.x0) as usize].iter_mut().for_each(|c| *c = (*c + *b as u16 * 64).min(16383));
            }
        }
        self.quieto = q;
    }

    pub fn pintar(&self, buf: &mut [u32], z: Caja) {
        let (p, k) = (Pincel::nuevo(&self.asp), self.caja);
        // cuánto ha girado cada banda del disco: las de dentro van más rápido
        let banda = [1.2f32, 0.55, 0.25].map(|v| ((self.giro * v / TAU).rem_euclid(1.0) * ANG as f32) as usize);
        let giro_de: [usize; RAD] = std::array::from_fn(|i| { let f = (R0 + (R1 - R0) * i as f32 / RAD as f32) / R1; ANG - banda[if f < 0.4 { 0 } else if f < 0.65 { 1 } else { 2 }] });
        for y in z.y0..z.y1 {
            let f = y as usize * self.w;
            let fila = &mut buf[f + z.x0 as usize..f + z.x1 as usize];
            // tramo de la fila que cae en la caja del disco; lo de los lados se calcula punto a punto
            let (a, b) = if y >= k.y0 && y < k.y1 { (k.x0.clamp(z.x0, z.x1), k.x1.clamp(z.x0, z.x1)) } else { (z.x1, z.x1) };
            p.fila(&self.halo, &mut fila[..(a - z.x0) as usize], z.x0, y);
            p.fila(&self.halo, &mut fila[(b - z.x0) as usize..], b, y);
            if a >= b {
                continue;
            }
            let m = (y - k.y0) as usize * (k.x1 - k.x0) as usize;
            let r = m + (a - k.x0) as usize..m + (b - k.x0) as usize;
            for ((d, q), (ang, r)) in fila[(a - z.x0) as usize..(b - z.x0) as usize].iter_mut().zip(&self.quieto[r.clone()]).zip(&self.mapa[r]) {
                let mut o = q.map(u32::from);
                if *r != FUERA {
                    let r = *r as usize % RAD;
                    let v = self.vetas[r * ANG + (*ang as usize + giro_de[r]) % ANG] as u32;
                    let l = &self.color[r];
                    for n in 0..3 {
                        o[n] += (l[n] * v) >> 7;
                    }
                }
                *d = (o[0] >> 6).min(255) << 16 | (o[1] >> 6).min(255) << 8 | (o[2] >> 6).min(255);
            }
        }
        self.estrellas(buf, z, &p);
        if !z.cruce(k).vacia() {
            let (s, c) = self.asp.inclinacion.to_radians().sin_cos();
            self.particulas(buf, z, s, c);
        }
    }

    /// Las de la caja ya van en `quieto`.
    fn estrellas(&self, buf: &mut [u32], z: Caja, p: &Pincel) {
        let (w, k) = (self.w as u32, self.caja);
        let desde = self.cielo.partition_point(|e| e.0 < z.y0 as u32 * w);
        for (i, b) in self.cielo[desde..].iter().take_while(|e| e.0 < z.y1 as u32 * w) {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let en_caja = x >= k.x0 && x < k.x1 && y >= k.y0 && y < k.y1;
            if x >= z.x0 && x < z.x1 && !en_caja && !p.dentro(x, y) {
                sumar(&mut buf[*i as usize], [*b as u32; 3]);
            }
        }
    }
    fn particulas(&self, buf: &mut [u32], z: Caja, s: f32, c: f32) {
        let a = &self.asp;
        for p in &self.part {
            let (sa, ca) = p.a.sin_cos();
            let r = p.r * a.r;
            let (u, v) = (ca * r, sa * r * SQ + p.z * r * 0.035);
            let (dx, dy) = (u * c - v * s, u * s + v * c);
            if sa < 0.0 && dx.hypot(dy) < a.r {
                continue;
            }
            let (x, y) = ((a.cx + dx) as i32, (a.cy + dy) as i32);
            if x < z.x0 || x >= z.x1 || y < z.y0 || y >= z.y1 {
                continue;
            }
            let t = (p.r - 1.4) / 4.9;
            let b = (1.0 - t) * (0.3 + 0.7 * (0.5 + 0.5 * ca)) * 0.7 * a.alfa * 255.0;
            sumar(&mut buf[y as usize * self.w + x as usize], hsl(a.tono - 24.0 * t, a.sat, 0.92 - 0.4 * t).map(|x| (x * b) as u32));
        }
    }
}

fn sumar(d: &mut u32, s: [u32; 3]) {
    *d = ((*d >> 16 & 255) + s[0]).min(255) << 16 | ((*d >> 8 & 255) + s[1]).min(255) << 8 | ((*d & 255) + s[2]).min(255);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repintar_la_zona_da_lo_mismo_que_pintarlo_todo() {
        let (w, h) = (300usize, 200usize);
        let asp = Aspecto { fondo: [8, 10, 15], tono: 44.0, sat: 1.0, cx: 150.0, cy: 90.0, r: 20.0, alfa: 1.0, inclinacion: -6.0, estrellas: 200, lente: true, resplandor: true, particulas: 100 };
        let todo = Caja::new(0, 0, w as i32, h as i32);
        let mut f = Fondo::default();
        assert!(f.preparar(w, h, asp.clone()));
        assert!(!f.preparar(w, h, asp));
        let mut a = vec![0; w * h];
        f.pintar(&mut a, todo);
        f.girar(30.0);
        let mut b = vec![0; w * h];
        f.pintar(&mut b, todo);
        assert_ne!(a, b, "el disco gira");
        f.pintar(&mut a, f.zona());
        assert!(a == b, "fuera de la zona no cambia nada");
    }
    #[test]
    fn ventana_minima_y_agujero_fuera() {
        let mut f = Fondo::default();
        f.preparar(4, 4, Aspecto { cx: -500.0, cy: 900.0, r: 60.0, alfa: 1.0, estrellas: 50, lente: true, ..Default::default() });
        f.pintar(&mut [0; 16], Caja::new(0, 0, 4, 4));
        assert!(f.zona().vacia());
    }
}
#[cfg(test)]
mod tiempo {
    use super::*;
    #[test]
    #[ignore = "mide, no comprueba"]
    fn coste_por_fotograma() {
        let (w, h) = (1100usize, 680usize);
        let mut f = Fondo::default();
        f.preparar(w, h, Aspecto { fondo: [8, 10, 15], tono: 44.0, sat: 1.0, cx: 580.0, cy: 217.0, r: 67.0, alfa: 1.0, inclinacion: -6.0, estrellas: 320, lente: true, resplandor: true, particulas: 900 });
        let mut b = vec![0; w * h];
        for (n, z) in [("todo", Caja::new(0, 0, w as i32, h as i32)), ("zona", f.zona())] {
            let t = std::time::Instant::now();
            for _ in 0..100 {
                f.girar(1.0);
                f.pintar(&mut b, z);
            }
            println!("{n} {z:?}: {:?}", t.elapsed() / 100);
        }
    }
}
