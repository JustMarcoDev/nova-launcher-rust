//! Descargas con reanudación, huella obligatoria cuando se conoce, reintentos y una cola que se puede pausar, cancelar o limitar.
//!
//! Cada archivo baja a `nombre.part`; al lado, `nombre.part.meta` recuerda de qué dirección y versión era para no mezclar trozos.
//! Solo al terminar y comprobar la huella se renombra: un archivo con su nombre definitivo siempre está entero.
use crate::datos::{con_sufijo, mover, Huella};
use crate::error::{Error, Result};
use crate::{candado, Core};
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Cola {
    pausa: AtomicBool,
    cancelar: AtomicBool,
    activas: AtomicUsize,
    /// Bytes por segundo; 0 = sin límite.
    limite: AtomicU64,
    bytes: AtomicU64,
    hecho: AtomicU64,
    total: AtomicU64,
    velocidad: AtomicU64,
    siguiente: Mutex<Option<Instant>>,
    reloj: AtomicBool,
}

impl Cola {
    pub fn limite(&self, mb: f64) -> f64 {
        let mb = mb.clamp(0.0, 100.0);
        self.limite.store((mb * 1048576.0) as u64, SeqCst);
        mb
    }
    pub fn pausar(&self, si: Option<bool>) -> bool {
        let v = si.unwrap_or(!self.pausa.load(SeqCst)) && self.activas.load(SeqCst) > 0;
        self.pausa.store(v, SeqCst);
        v
    }
    pub fn cancelar(&self) {
        if self.activas.load(SeqCst) > 0 {
            self.cancelar.store(true, SeqCst);
            self.pausa.store(false, SeqCst);
        }
    }
    pub fn estado(&self) -> Value {
        let falta = self.total.load(SeqCst).saturating_sub(self.hecho.load(SeqCst));
        let v = self.velocidad.load(SeqCst);
        json!({
            "active": self.activas.load(SeqCst), "paused": self.pausa.load(SeqCst), "limit": self.limite.load(SeqCst) as f64 / 1048576.0,
            "speed": v, "left": falta, "eta": if v > 1024 { falta / v } else { 0 }
        })
    }
    fn vivo(&self) -> Result<()> {
        if self.cancelar.load(SeqCst) { Err(Error::cancelado()) } else { Ok(()) }
    }
    fn dormir(&self, d: Duration) -> Result<()> {
        let fin = Instant::now() + d;
        while Instant::now() < fin {
            self.vivo()?;
            std::thread::sleep((fin - Instant::now()).min(Duration::from_millis(150)));
        }
        self.vivo()
    }
    fn trozo(&self, n: u64) -> Result<()> {
        while self.pausa.load(SeqCst) {
            self.vivo()?;
            std::thread::sleep(Duration::from_millis(120));
        }
        self.vivo()?;
        self.bytes.fetch_add(n, SeqCst);
        self.hecho.fetch_add(n, SeqCst);
        let lim = self.limite.load(SeqCst);
        if lim > 0 {
            let espera = {
                let mut s = candado(&self.siguiente);
                let base = s.unwrap_or_else(Instant::now).max(Instant::now());
                let t = base + Duration::from_secs_f64(n as f64 / lim as f64);
                *s = Some(t);
                t.saturating_duration_since(Instant::now() + Duration::from_millis(300))
            };
            if !espera.is_zero() {
                self.dormir(espera.min(Duration::from_secs(5)))?;
            }
        }
        Ok(())
    }
}

/// Mientras vive, la cola cuenta como activa. Al irse la última, se olvida la cancelación.
struct Activa<'a>(&'a Core);
impl Drop for Activa<'_> {
    fn drop(&mut self) {
        let q = &self.0.dq;
        if q.activas.fetch_sub(1, SeqCst) == 1 {
            for b in [&q.cancelar, &q.pausa] {
                b.store(false, SeqCst);
            }
            for n in [&q.hecho, &q.total, &q.velocidad, &q.bytes] {
                n.store(0, SeqCst);
            }
        }
        self.0.host.emitir("dq", q.estado());
    }
}

#[derive(Default)]
pub struct Opc<'a> {
    pub huella: Option<Huella>,
    /// Forma parte de un grupo cuyo total ya está contado.
    pub en_grupo: bool,
    pub avance: Option<&'a (dyn Fn(u64, u64) + Sync)>,
}
impl Opc<'_> {
    pub fn con(huella: Option<Huella>) -> Self {
        Opc { huella, ..Default::default() }
    }
}

fn esperas() -> [Duration; 3] {
    if cfg!(test) { [Duration::from_millis(10); 3] } else { [1, 3, 8].map(Duration::from_secs) }
}

impl Core {
    fn activar(&self) -> Activa<'_> {
        self.dq.activas.fetch_add(1, SeqCst);
        Activa(self)
    }
    /// Hilo que mide la velocidad y avisa a la interfaz mientras haya descargas.
    pub fn arrancar_reloj(self: &Arc<Self>) {
        if self.dq.reloj.swap(true, SeqCst) {
            return;
        }
        let c = Arc::downgrade(self);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(700));
            let Some(c) = c.upgrade() else { return };
            if c.dq.activas.load(SeqCst) > 0 {
                let b = c.dq.bytes.swap(0, SeqCst);
                c.dq.velocidad.store(b * 10 / 7, SeqCst);
                c.host.emitir("dq", c.dq.estado());
            }
        });
    }

    /// Baja `url` a `dest`. Reanuda, comprueba la huella y reintenta 3 veces.
    pub fn bajar(&self, url: &str, dest: &Path, o: Opc) -> Result<u64> {
        let _a = self.activar();
        let part = con_sufijo(dest, ".part");
        let meta = con_sufijo(dest, ".part.meta");
        let limpiar = || {
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&meta);
        };
        if let Some(d) = dest.parent() {
            fs::create_dir_all(d)?;
        }
        // bytes de este archivo que ya cuentan en el total de la cola
        let contados = AtomicU64::new(0);
        let mut err = Error::new("sin respuesta");
        let mut corrupto = 0;
        for (i, espera) in [Some(Duration::ZERO)].into_iter().chain(esperas().map(Some)).enumerate() {
            if i > 0 {
                if !o.en_grupo {
                    self.estado(format!("Se cortó la descarga: reintentando ({i} de 3)…"));
                }
                if let Err(e) = self.dq.dormir(espera.unwrap_or_default()) {
                    limpiar();
                    return Err(e);
                }
            }
            // el último intento va a un servidor alternativo, si lo hay y la huella permite fiarse de lo que llegue
            let otro = if i == 3 && o.huella.is_some() { crate::red::espejo(url) } else { None };
            match self.trozos(otro.as_deref().unwrap_or(url), &part, &meta, &o, &contados) {
                Ok(n) => {
                    if let Some(h) = &o.huella {
                        if !h.coincide(&part)? {
                            limpiar();
                            err = Error::new("Archivo corrupto: la huella no coincide");
                            corrupto += 1;
                            if corrupto > 1 {
                                break;
                            }
                            continue;
                        }
                    }
                    let _ = fs::remove_file(&meta);
                    mover(&part, dest)?;
                    return Ok(n);
                }
                Err(e) if e.cancelado => {
                    limpiar();
                    return Err(e);
                }
                Err(e) => {
                    let definitivo = e.http.is_some_and(|c| (400..500).contains(&c) && c != 408 && c != 429);
                    err = e.con("Descarga fallida");
                    if definitivo {
                        limpiar();
                        break;
                    }
                }
            }
        }
        Err(err)
    }

    fn trozos(&self, url: &str, part: &Path, meta: &Path, o: &Opc, contados: &AtomicU64) -> Result<u64> {
        self.dq.vivo()?;
        let mut tam = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        let m: Value = fs::read(meta).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        // sin ETag ni fecha no se puede saber si es el mismo archivo: solo se reanuda si al final hay huella que lo confirme
        let marca = m["e"].as_str().filter(|x| !x.is_empty() && !x.starts_with("W/")).or(m["m"].as_str().filter(|x| !x.is_empty()));
        if tam > 0 && (m["u"] != url || (marca.is_none() && o.huella.is_none())) {
            tam = 0;
        }
        let mut p = self.red.http.get(url).header("Accept-Encoding", "identity");
        if tam > 0 {
            p = p.header("Range", format!("bytes={tam}-"));
            if let Some(x) = marca {
                p = p.header("If-Range", x);
            }
        }
        let mut r = p.send()?;
        let cab = |r: &reqwest::blocking::Response, k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let c = r.status().as_u16();
        if c == 416 {
            let _ = fs::remove_file(part);
            return Err(Error::new("no se pudo reanudar"));
        }
        if !r.status().is_success() {
            return Err(Error::http(c));
        }
        if tam > 0 && (c != 206 || !cab(&r, "content-range").starts_with(&format!("bytes {tam}-"))) {
            if c == 206 {
                let _ = fs::remove_file(part);
                return Err(Error::new("el servidor no reanudó bien"));
            }
            tam = 0;
        }
        let len = r.content_length().unwrap_or(0);
        if o.en_grupo {
            let ya = contados.swap(tam, SeqCst);
            self.dq.hecho.fetch_add(tam.saturating_sub(ya), SeqCst);
        } else {
            self.dq.total.fetch_add(len, SeqCst);
        }
        let mut f = fs::OpenOptions::new().create(true).write(true).append(tam > 0).truncate(tam == 0).open(part)?;
        if tam == 0 {
            fs::write(meta, json!({"u": url, "e": cab(&r, "etag"), "m": cab(&r, "last-modified")}).to_string())?;
        }
        let mut buf = vec![0u8; 64 << 10];
        let mut n = 0u64;
        let res = loop {
            let k = match r.read(&mut buf) {
                Ok(0) => break Ok(()),
                Ok(k) => k,
                Err(_) => break Err(Error::new("se cortó la conexión")),
            };
            if let Err(e) = self.dq.trozo(k as u64).and_then(|()| f.write_all(&buf[..k]).map_err(Error::from)) {
                break Err(e);
            }
            n += k as u64;
            contados.fetch_add(k as u64, SeqCst);
            if let Some(a) = o.avance {
                a(tam + n, tam + len);
            }
        };
        if !o.en_grupo && len > n {
            self.dq.total.fetch_sub(len - n, SeqCst);
        }
        res?;
        f.sync_all()?;
        if len > 0 && n != len {
            return Err(Error::new("llegó incompleta"));
        }
        Ok(tam + n)
    }

    /// Reparte trabajo entre `hilos`. Al primer error se deja de empezar cosas nuevas y se devuelve.
    pub fn repartir<T: Sync>(&self, items: &[T], hilos: usize, peso: impl Fn(&T) -> u64, f: impl Fn(&T) -> Result<()> + Sync) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let _a = self.activar();
        self.dq.total.fetch_add(items.iter().map(&peso).sum(), SeqCst);
        let i = AtomicUsize::new(0);
        let err: Mutex<Option<Error>> = Mutex::new(None);
        std::thread::scope(|s| {
            for _ in 0..hilos.clamp(1, items.len()) {
                s.spawn(|| {
                    while let Some(x) = items.get(i.fetch_add(1, SeqCst)) {
                        if let Err(e) = self.dq.vivo().and_then(|()| f(x)) {
                            candado(&err).get_or_insert(e);
                            i.store(items.len(), SeqCst);
                            return;
                        }
                    }
                });
            }
        });
        err.into_inner().unwrap_or_else(|e| e.into_inner()).map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datos::sha1_hex;
    use crate::pruebas::core;
    use std::net::TcpListener;

    type Visto = Arc<Mutex<Vec<String>>>;
    /// Servidor HTTP mínimo: `f(número de petición, cabeceras)` devuelve la respuesta en bruto; luego se corta la conexión.
    fn servidor(f: impl Fn(usize, &str) -> Vec<u8> + Send + 'static) -> (String, Visto) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let u = format!("http://{}/a.bin", l.local_addr().unwrap());
        let v: Visto = Default::default();
        let v2 = v.clone();
        std::thread::spawn(move || {
            for (n, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let mut b = [0u8; 4096];
                let k = s.read(&mut b).unwrap_or(0);
                let q = String::from_utf8_lossy(&b[..k]).to_lowercase();
                candado(&v2).push(q.clone());
                let _ = s.write_all(&f(n, &q));
                let _ = s.flush();
            }
        });
        (u, v)
    }
    fn resp(cab: &str, cuerpo: &[u8]) -> Vec<u8> {
        [format!("HTTP/1.1 {cab}\r\nConnection: close\r\n\r\n").as_bytes(), cuerpo].concat()
    }

    #[test]
    fn se_corta_y_reanuda() {
        let datos: Vec<u8> = (0..200_000u32).map(|x| x as u8).collect();
        let h = Huella::Sha1(sha1_hex(&datos));
        let d2 = datos.clone();
        let (u, visto) = servidor(move |n, _| {
            if n == 0 {
                resp("200 OK\r\nETag: \"v1\"\r\nContent-Length: 200000", &d2[..80_000])
            } else {
                resp("206 Partial Content\r\nETag: \"v1\"\r\nContent-Range: bytes 80000-199999/200000\r\nContent-Length: 120000", &d2[80_000..])
            }
        });
        let (d, c) = core();
        let f = d.path().join("x/a.bin");
        assert_eq!(c.bajar(&u, &f, Opc::con(Some(h))).unwrap(), 200_000);
        assert_eq!(fs::read(&f).unwrap(), datos);
        let v = candado(&visto);
        assert!(v[1].contains("range: bytes=80000-") && v[1].contains("if-range: \"v1\""), "{v:?}");
        assert!(!con_sufijo(&f, ".part").exists() && !con_sufijo(&f, ".part.meta").exists());
        assert_eq!(c.dq.estado()["active"], 0);
    }
    #[test]
    fn huella_mala_no_deja_nada() {
        let (u, visto) = servidor(|_, _| resp("200 OK\r\nContent-Length: 4", b"malo"));
        let (d, c) = core();
        let f = d.path().join("a.jar");
        let e = c.bajar(&u, &f, Opc::con(Some(Huella::Sha1("0".repeat(40))))).unwrap_err();
        assert!(e.msg.contains("huella"), "{e}");
        assert!(!f.exists() && !con_sufijo(&f, ".part").exists());
        assert_eq!(candado(&visto).len(), 2, "una segunda oportunidad y ya");
    }
    #[test]
    fn un_404_no_se_repite() {
        let (u, visto) = servidor(|_, _| resp("404 Not Found\r\nContent-Length: 0", b""));
        let (d, c) = core();
        assert_eq!(c.bajar(&u, &d.path().join("a"), Opc::default()).unwrap_err().http, None.or(Some(404)));
        assert_eq!(candado(&visto).len(), 1);
    }
    #[test]
    fn el_archivo_cambio_en_el_servidor() {
        let (u, _) = servidor(|_, _| resp("200 OK\r\nETag: \"v2\"\r\nContent-Length: 5", b"nuevo"));
        let (d, c) = core();
        let f = d.path().join("a");
        fs::write(con_sufijo(&f, ".part"), "viejo-y-largo").unwrap();
        fs::write(con_sufijo(&f, ".part.meta"), json!({"u": u, "e": "\"v1\""}).to_string()).unwrap();
        c.bajar(&u, &f, Opc::default()).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"nuevo");
    }
    #[test]
    fn cancelar_un_grupo() {
        let (_d, c) = core();
        let n = AtomicUsize::new(0);
        let e = c.repartir(&[1, 2, 3, 4, 5, 6], 2, |_| 10, |_| {
            n.fetch_add(1, SeqCst);
            c.dq.cancelar();
            Ok(())
        });
        assert!(e.unwrap_err().cancelado);
        assert!(n.load(SeqCst) <= 2);
        assert!(c.repartir(&[1], 1, |_| 0, |_| Ok(())).is_ok(), "después se puede volver a descargar");
    }
}
