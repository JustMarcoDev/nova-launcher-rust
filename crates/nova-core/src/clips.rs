//! Clips de los últimos 30 segundos (apagados de fábrica): mientras se juega se graba la ventana de Minecraft, sin sonido, y con F8 se guarda.
//!
//! Un vídeo ya codificado no se puede cortar por delante, así que hay dos grabaciones escalonadas que se reinician cada minuto:
//! siempre hay una con entre 30 y 60 segundos, y esa es el clip.
use crate::error::{Error, Result};
use crate::{candado, sistema, Core};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Orden = Sender<Result<PathBuf>>;
#[derive(Default)]
pub struct Memoria(Mutex<Option<(String, Sender<Orden>)>>);

const MITAD: f64 = 30.0;
const FPS: u32 = 30;

impl Core {
    /// Por qué no se pueden usar; vacío si se pueden.
    pub fn clips_por_que(&self) -> &'static str {
        if self.cfg()["lowRam"] == true || sistema::ram_total_gb() <= 8 { "Clips desactivados: este PC tiene poca RAM" } else { "" }
    }
    pub fn clips_activos(&self) -> bool {
        self.cfg()["clips"] == true && self.clips_por_que().is_empty()
    }
    pub(crate) fn empezar_clips(self: &Arc<Self>, id: &str, pid: u32) {
        if !self.clips_activos() {
            return;
        }
        let (tx, rx) = channel();
        *candado(&self.clips.0) = Some((id.into(), tx));
        let (tmp, dest) = (self.root.join("cache").join("clips"), self.dir_ins(id).join("screenshots"));
        let c = self.clone();
        std::thread::spawn(move || {
            let _ = crate::datos::borrar(&tmp);
            if let Err(e) = std::fs::create_dir_all(&tmp).map_err(Error::from).and_then(|()| grabar(pid, &tmp, &dest, &rx)) {
                c.log(format!("Clips: no se puede grabar la ventana del juego ({}).\n", e.msg));
            }
            let _ = crate::datos::borrar(&tmp);
        });
    }
    pub(crate) fn parar_clips(&self, id: &str) {
        let mut g = candado(&self.clips.0);
        if g.as_ref().is_some_and(|x| x.0 == id) {
            *g = None;
        }
    }
    /// F8 dentro del juego.
    pub(crate) fn guardar_clip(self: &Arc<Self>, id: &str) {
        let (tx, rx) = channel();
        let ok = candado(&self.clips.0).as_ref().is_some_and(|x| x.0 == id && x.1.send(tx).is_ok());
        let c = self.clone();
        let id = id.to_string();
        std::thread::spawn(move || match ok.then(|| rx.recv_timeout(Duration::from_secs(20))) {
            Some(Ok(Ok(f))) => {
                let n = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // el mod da el clip por guardado cuando ve aparecer un .webm: se le enseña uno vacío un momento
                let s = f.with_extension("webm");
                let _ = std::fs::write(&s, b"");
                c.estado(format!("Clip guardado: {n}"));
                c.host.emitir("shot:new", serde_json::json!({"id": id, "file": n}));
                c.logro("clips", 1);
                std::thread::sleep(Duration::from_millis(1500));
                let _ = std::fs::remove_file(s);
            }
            Some(Ok(Err(e))) => c.aviso_juego("download", &e.msg),
            _ => c.aviso_juego("download", "No se pudo guardar el clip"),
        });
    }
}

#[cfg(not(windows))]
fn grabar(_: u32, _: &std::path::Path, _: &std::path::Path, _: &Receiver<Orden>) -> Result<()> {
    Ok(())
}
#[cfg(windows)]
fn grabar(pid: u32, tmp: &std::path::Path, dest: &std::path::Path, rx: &Receiver<Orden>) -> Result<()> {
    use crate::medios::{ventana_de, Captura, Mp4};
    use std::time::Instant;
    struct Toma {
        v: Mp4,
        f: PathBuf,
        desde: f64,
    }
    // la ventana tarda en abrirse; hasta entonces solo se puede contestar que aún no hay clip
    let hwnd = loop {
        match rx.recv_timeout(Duration::from_secs(4)) {
            Ok(r) => drop(r.send(Err(Error::new("Aún no hay nada grabado: espera unos segundos")))),
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Some(h) = ventana_de(pid) {
            break h;
        }
    };
    let mut cap = Captura::abrir(hwnd)?;
    let (a, b) = cap.tamano();
    let k = (1280.0 / f64::from(a)).min(720.0 / f64::from(b)).min(1.0);
    // H.264 pide medidas pares
    let (w, h) = (((f64::from(a) * k) as u32).max(64) & !1, ((f64::from(b) * k) as u32).max(64) & !1);
    let t0 = Instant::now();
    let mut n = 0u32;
    let mut nueva = |desde: f64| -> Result<Toma> {
        n += 1;
        let f = tmp.join(format!("toma-{n}.mp4"));
        Ok(Toma { v: Mp4::crear(&f, w, h, FPS, 5_000_000)?, f, desde })
    };
    let mut tomas = vec![nueva(0.0)?];
    let (mut im, mut hay) = (vec![], false);
    let paso = Duration::from_secs_f64(1.0 / f64::from(FPS));
    let mut prox = Instant::now();
    loop {
        prox = (prox + paso).max(Instant::now());
        let orden = match rx.recv_timeout(prox.saturating_duration_since(Instant::now())) {
            Ok(r) => Some(r),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        let t = t0.elapsed().as_secs_f64();
        if let Some(r) = orden {
            // la que más lleva grabado
            if t - tomas[0].desde < 5.0 || !hay {
                let _ = r.send(Err(Error::new("Aún no hay nada grabado: espera unos segundos")));
                continue;
            }
            let x = tomas.remove(0);
            tomas.push(nueva(t)?);
            let h = sistema::hora();
            let f = dest.join(format!("nova-clip-{}{:02}{:02}-{:02}{:02}{:02}.mp4", h.0, h.1, h.2, h.3, h.4, h.5));
            let _ = r.send(x.v.acabar().and_then(|()| {
                std::fs::create_dir_all(dest)?;
                crate::datos::mover(&x.f, &f)?;
                Ok(f)
            }));
            continue;
        }
        if t - tomas[0].desde >= MITAD * 2.0 {
            let x = tomas.remove(0);
            let _ = x.v.acabar();
            let _ = std::fs::remove_file(x.f);
        }
        if tomas.len() < 2 && t - tomas.last().map_or(0.0, |x| x.desde) >= MITAD {
            tomas.push(nueva(t)?);
        }
        // si el juego no ha pintado nada nuevo se repite la imagen: el vídeo no se acelera
        hay |= cap.leer(w as usize, h as usize, &mut im)?;
        if hay {
            for x in &mut tomas {
                let d = x.desde;
                x.v.poner(&im, t - d, 1.0 / f64::from(FPS))?;
            }
        }
    }
}
