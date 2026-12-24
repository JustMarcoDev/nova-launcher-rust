#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Ventana de Nova Launcher. Todo se dibuja por software y solo cuando algo cambia; la lógica está en `nova-core`.
#![recursion_limit = "512"]
mod anfitrion;
mod ajustes;
mod app;
mod catalogo;
mod controles;
mod figura;
mod fondo;
mod foto;
mod fuentes;
mod icono;
mod idioma;
mod imagenes;
mod lamina;
mod mas;
mod mas_ventanas;
mod nova_menu;
mod paginas;
mod pintor;
mod ventanas;

use anfitrion::{Anfitrion, Ev, HWND, SALIR};
use app::{App, Orden};
use fondo::{Aspecto, Fondo};
use nova_core::{datos, sistema, Core, Ventana};
use pintor::{Caja, Pintor};
use serde_json::{json, Value};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
use winit::window::{Icon, Window, WindowId};

fn carpeta_datos() -> Option<PathBuf> {
    // NOVA_RUST_DIR permite probar con una carpeta aparte
    std::env::var_os("NOVA_RUST_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(PathBuf::from(std::env::var_os("APPDATA")?).join(".nova-rust")))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(pid) = args.iter().find_map(|a| a.strip_prefix("--tras=")?.parse().ok()) {
        sistema::esperar_proceso(pid, 15_000);
    }
    if let Err(e) = arrancar(&args) {
        anfitrion::mensaje(&format!("No se ha podido abrir el launcher.\n\n{e}"));
        std::process::exit(1);
    }
}

fn arrancar(args: &[String]) -> Result<(), String> {
    let root = carpeta_datos().ok_or("Windows no indica la carpeta de datos")?;
    let Some(aviso) = anfitrion::unica(&root, nova_core::enlace(args).as_deref()) else { return Ok(()) };
    let bucle = EventLoop::<Ev>::with_user_event().build().map_err(|e| e.to_string())?;
    let proxy = bucle.create_proxy();
    anfitrion::escuchar(aviso, proxy.clone());
    let (tx, rx) = mpsc::channel();
    let core = Core::abrir(root, args, Arc::new(Anfitrion { tx: Mutex::new(tx.clone()), proxy: proxy.clone() })).map_err(|e| e.msg)?;
    let mut p = Programa { core, tx, rx: Some(rx), proxy, v: None };
    bucle.run_app(&mut p).map_err(|e| e.to_string())
}

struct Programa {
    core: Arc<Core>,
    tx: mpsc::Sender<app::Hecho>,
    rx: Option<mpsc::Receiver<app::Hecho>>,
    proxy: EventLoopProxy<Ev>,
    v: Option<Marco>,
}
/// La ventana y lo que hace falta para pintarla.
struct Marco {
    win: Rc<Window>,
    sup: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    ctx: egui::Context,
    ent: egui_winit::State,
    app: App,
    pintor: Pintor,
    fondo: Fondo,
    /// El fondo del menú de Nova, si se ha elegido verlo también aquí.
    foto: Option<foto::Foto>,
    /// Lo último que dibujó la interfaz: al girar el disco se vuelve a poner encima sin recalcularla.
    prims: Vec<egui::ClippedPrimitive>,
    ppp: f32,
    tam: (u32, u32),
    /// Lo pintado hasta ahora no sirve: hay que repintar la ventana entera.
    todo: bool,
    filtro: String,
    foco: bool,
    prox_ui: Option<Instant>,
    /// Cuándo se compuso la interfaz por última vez.
    ult_ui: Instant,
    ult_giro: Instant,
}
/// Tiempo mínimo entre dos composiciones: un ratón rápido avisa mil veces por segundo y no hace falta dibujarlas todas.
const MINIMO_UI: Duration = Duration::from_millis(8);

impl ApplicationHandler<Ev> for Programa {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.v.is_some() {
            return;
        }
        match self.abrir(el) {
            Ok(m) => self.v = Some(m),
            Err(e) => {
                anfitrion::mensaje(&e);
                el.exit();
            }
        }
    }
    fn new_events(&mut self, _: &ActiveEventLoop, c: StartCause) {
        if let (StartCause::ResumeTimeReached { .. }, Some(m)) = (c, &mut self.v) {
            let ya = Instant::now();
            if m.prox_ui.is_some_and(|t| t <= ya) {
                m.prox_ui = None;
                m.win.request_redraw();
            } else if m.espera_giro().is_some_and(|t| m.ult_giro + t <= ya) {
                m.girar();
            }
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(m) = &self.v else { return };
        let giro = m.espera_giro().map(|t| m.ult_giro + t);
        let t = match (giro, m.prox_ui) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) };
        el.set_control_flow(t.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
    fn user_event(&mut self, el: &ActiveEventLoop, e: Ev) {
        let Some(m) = &mut self.v else { return };
        match e {
            Ev::Despertar => {
                match m.app.recoger() {
                    Some(0) => m.win.request_redraw(),
                    Some(ms) => {
                        let t = Instant::now() + Duration::from_millis(ms);
                        m.prox_ui = Some(m.prox_ui.map_or(t, |x| x.min(t)));
                    }
                    None => {}
                }
                return;
            }
            Ev::Salir => {
                m.guardar_geometria(&self.core.root);
                el.exit();
                return;
            }
            Ev::Mostrar => {
                m.mostrar();
                m.app.enlace_pendiente();
            }
            Ev::Ventana(v) => match v {
                Ventana::Minimizar => m.win.set_minimized(true),
                Ventana::Maximizar => m.win.set_maximized(!m.win.is_maximized()),
                Ventana::Cerrar => self.cerrar(el),
                Ventana::Ocultar => m.win.set_visible(false),
                Ventana::Mostrar => m.mostrar(),
            },
            Ev::Accesible(a) => match a.window_event {
                accesskit_winit::WindowEvent::InitialTreeRequested => m.ctx.enable_accesskit(),
                accesskit_winit::WindowEvent::ActionRequested(r) => m.ent.on_accesskit_action_request(r),
                accesskit_winit::WindowEvent::AccessibilityDeactivated => m.ctx.disable_accesskit(),
            },
        }
        if let Some(m) = &self.v {
            m.win.request_redraw();
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(m) = &mut self.v else { return };
        match &e {
            WindowEvent::RedrawRequested => {
                m.dibujar();
                let ordenes = std::mem::take(&mut m.app.ordenes);
                for o in ordenes {
                    let Some(m) = &self.v else { return };
                    match o {
                        Orden::Mover => drop(m.win.drag_window()),
                        Orden::Borde(d) => drop(m.win.drag_resize_window(d)),
                        Orden::Minimizar => m.win.set_minimized(true),
                        Orden::Maximizar => m.win.set_maximized(!m.win.is_maximized()),
                        Orden::Cerrar => self.cerrar(el),
                    }
                }
                return;
            }
            WindowEvent::CloseRequested => return self.cerrar(el),
            WindowEvent::Focused(f) => {
                m.foco = *f;
                if *f {
                    m.app.leer_fondo();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => icono::olvidar(),
            WindowEvent::HoveredFile(_) => m.app.arrastrando = true,
            WindowEvent::HoveredFileCancelled => m.app.arrastrando = false,
            WindowEvent::DroppedFile(f) => m.app.soltar(f),
            _ => {}
        }
        if m.ent.on_window_event(&m.win, &e).repaint {
            let t = m.ult_ui + MINIMO_UI;
            if Instant::now() < t {
                m.prox_ui = Some(m.prox_ui.map_or(t, |x| x.min(t)));
            } else {
                m.win.request_redraw();
            }
        }
    }
}

impl Programa {
    fn abrir(&mut self, el: &ActiveEventLoop) -> Result<Marco, String> {
        let g = Geometria::leer(&self.core.root);
        let mut a = Window::default_attributes()
            .with_title("Nova Launcher Rust")
            .with_inner_size(LogicalSize::new(g.ancho, g.alto))
            .with_min_inner_size(LogicalSize::new(900.0, 560.0))
            .with_decorations(false)
            .with_undecorated_shadow(true)
            .with_maximized(g.maximizada)
            .with_visible(false)
            .with_window_icon(Icon::from_resource(1, None).ok());
        if let Some((x, y)) = g.lugar(el) {
            a = a.with_position(LogicalPosition::new(x, y));
        } else if let Some(m) = el.primary_monitor() {
            let (e, t, p) = (m.scale_factor(), m.size(), m.position());
            a = a.with_position(PhysicalPosition::new(p.x + ((t.width as f64 - g.ancho * e) / 2.0) as i32, p.y + ((t.height as f64 - g.alto * e) / 2.0) as i32));
        }
        let win = Rc::new(el.create_window(a).map_err(|e| e.to_string())?);
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(RawWindowHandle::Win32(h)) = win.window_handle().map(|h| h.as_raw()) {
                HWND.store(h.hwnd.get(), SeqCst);
            }
        }
        let sup = softbuffer::Context::new(win.clone()).and_then(|c| softbuffer::Surface::new(&c, win.clone())).map_err(|e| e.to_string())?;
        let ctx = egui::Context::default();
        ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.tessellation_options.feathering_size_in_pixels = 1.0;
        });
        let mut ent = egui_winit::State::new(ctx.clone(), egui::ViewportId::ROOT, &*win, Some(win.scale_factor() as f32), win.theme(), Some(1024));
        ent.init_accesskit(el, &win, self.proxy.clone());
        let app = App::nueva(self.core.clone(), self.tx.clone(), self.rx.take().ok_or("sin canal")?, self.proxy.clone(), &ctx);
        let mut m = Marco { win, sup, ctx, ent, app, pintor: Pintor::default(), fondo: Fondo::default(), foto: None, prims: vec![], ppp: 1.0, tam: (0, 0), todo: true, filtro: String::new(), foco: true, prox_ui: None, ult_giro: Instant::now(), ult_ui: Instant::now() };
        // el primer fotograma se pinta antes de enseñar la ventana: nunca se ve en blanco
        m.dibujar();
        m.win.set_visible(true);
        m.win.focus_window();
        m.win.request_redraw();
        let c = self.core.clone();
        self.core.arrancar_reloj();
        self.core.servicios();
        if std::env::var_os("NOVA_RUST_DIR").is_none() {
            std::thread::spawn(anfitrion::abrir_enlaces);
        }
        std::thread::spawn(move || c.podar_cache());
        Ok(m)
    }
    fn cerrar(&mut self, el: &ActiveEventLoop) {
        if let Some(m) = &self.v {
            m.guardar_geometria(&self.core.root);
            // con Minecraft abierto se queda oculto hasta que termine, para apuntar el tiempo jugado y explicar un cierre con error
            if self.core.alguna_abierta() {
                m.win.set_visible(false);
                SALIR.store(true, SeqCst);
                return;
            }
        }
        el.exit();
    }
}

impl Marco {
    fn mostrar(&self) {
        SALIR.store(false, SeqCst);
        self.win.set_visible(true);
        self.win.set_minimized(false);
        self.win.focus_window();
    }
    fn guardar_geometria(&self, root: &Path) {
        Geometria::guardar(&self.win, root);
    }
    fn visible(&self) -> bool {
        self.tam.0 > 0 && self.win.is_visible() != Some(false) && self.win.is_minimized() != Some(true)
    }

    /// Lo que cambia solo: el disco, o el vídeo entero.
    fn zona(&self) -> Caja {
        if self.foto.is_some() { Caja::new(0, 0, self.tam.0 as i32, self.tam.1 as i32) } else { self.fondo.zona() }
    }
    /// Cada cuánto toca girar el disco; `None` si está parado.
    fn espera_giro(&self) -> Option<Duration> {
        let mut f = self.app.fps(self.foco) as f32;
        if let Some(x) = &self.foto {
            f = f.min(x.fps()?);
        }
        (f > 0.0 && !self.zona().vacia() && self.visible()).then(|| Duration::from_secs_f64(1.0 / f as f64))
    }

    fn dibujar(&mut self) {
        let t = self.win.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(t.width), NonZeroU32::new(t.height)) else {
            self.tam = (0, 0);
            return;
        };
        self.ult_ui = Instant::now();
        let mut todo = std::mem::take(&mut self.todo);
        if self.tam != (t.width, t.height) {
            todo = true;
            if self.sup.resize(w, h).is_err() {
                return;
            }
            self.tam = (t.width, t.height);
        }
        self.app.recoger();
        let mut ent = self.ent.take_egui_input(&self.win);
        self.ppp = self.win.scale_factor() as f32;
        ent.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(t.width as f32, t.height as f32) / self.ppp));
        self.app.maximizada = self.win.is_maximized();
        let app = &mut self.app;
        let sal = self.ctx.run_ui(ent, |ui| app.ui(ui));
        self.ent.handle_platform_output(&self.win, sal.platform_output);
        self.pintor.texturas(&sal.textures_delta);
        // si las letras o una imagen cambian de sitio en su textura, lo pintado antes ya no sirve para comparar
        todo |= self.ppp != sal.pixels_per_point || !sal.textures_delta.free.is_empty() || sal.textures_delta.set.values().flatten().any(|d| d.pos.is_none());
        self.ppp = sal.pixels_per_point;
        let prims = self.ctx.tessellate(sal.shapes, self.ppp);
        let zona = pintor::cambios(&self.prims, &prims, self.ppp);
        self.prims = prims;
        self.prox_ui = sal.viewport_output.get(&egui::ViewportId::ROOT).and_then(|v| self.ult_ui.checked_add(v.repaint_delay.max(MINIMO_UI)));

        let asp = self.aspecto();
        let filtro = self.app.cfg["cb"].as_str().unwrap_or("");
        if self.foto.as_ref().map(|f| &f.de) != self.app.fondo_menu.as_ref() {
            self.foto = self.app.fondo_menu.as_deref().and_then(foto::Foto::abrir);
            if self.foto.is_none() {
                self.app.fondo_menu = None;
            }
            todo = true;
        }
        todo |= match &mut self.foto {
            Some(f) => f.preparar(t.width as usize, t.height as usize, if self.app.hueco.is_some() { 190 } else { 110 }),
            None => self.fondo.preparar(t.width as usize, t.height as usize, asp),
        };
        todo |= filtro != self.filtro;
        self.filtro.replace_range(.., filtro);
        let entera = Caja::new(0, 0, t.width as i32, t.height as i32);
        // se copia entera aunque se pinte un trozo: Windows puede haber perdido lo que había (al restaurar la ventana, por ejemplo)
        self.presentar(zona.filter(|_| !todo).unwrap_or(entera), entera);
        self.pintor.soltar(&sal.textures_delta);
    }
    fn girar(&mut self) {
        let ya = Instant::now();
        let k = (ya - self.ult_giro).as_secs_f32().min(0.2) * 60.0;
        self.ult_giro = ya;
        if let Some(f) = &mut self.foto {
            if !f.avanzar(k / 60.0) {
                return;
            }
        } else {
            self.fondo.girar(k * self.app.velocidad());
        }
        self.presentar(self.zona(), self.zona());
    }
    fn presentar(&mut self, z: Caja, copia: Caja) {
        let (w, h) = self.tam;
        let entera = Caja::new(0, 0, w as i32, h as i32);
        let (z, copia) = (z.cruce(entera), copia.cruce(entera));
        if copia.vacia() {
            return;
        }
        let Ok(mut b) = self.sup.buffer_mut() else { return };
        if !z.vacia() {
            match &self.foto {
                Some(f) => f.pintar(&mut b, z),
                None => self.fondo.pintar(&mut b, z),
            }
            self.pintor.pintar(&mut b, w as usize, z, &self.prims, self.ppp);
            pintor::filtrar(&mut b, w as usize, z, self.app.cfg["cb"].as_str().unwrap_or(""));
        }
        let n = |x: i32| NonZeroU32::new(x as u32).unwrap_or(NonZeroU32::MIN);
        let _ = b.present_with_damage(&[softbuffer::Rect { x: copia.x0 as u32, y: copia.y0 as u32, width: n(copia.x1 - copia.x0), height: n(copia.y1 - copia.y0) }]);
    }
    fn aspecto(&self) -> Aspecto {
        let (c, e) = (&self.app.cfg, self.ppp);
        let n = |k: &str, d: f64| c[k].as_f64().unwrap_or(d) as f32;
        let (w, h) = (self.tam.0 as f32, self.tam.1 as f32);
        let tam = n("bhSize", 100.0) / 100.0;
        // en Inicio, grande sobre el botón de jugar; en lo demás, pequeño y tenue a un lado
        let (cx, cy, r, alfa) = match self.app.hueco {
            Some(q) => (q.center().x * e, (q.top() + q.height() * 0.34) * e, (q.height() * 0.2).min(75.0) * tam * e, 1.0),
            None => (w * 0.72, h * 0.52, (h * 0.1).min(50.0 * e) * tam, if c["bhOther"] == false { 0.0 } else { 0.38 }),
        };
        let (tono, sat) = app::AGUJEROS.iter().find(|x| c["bh"] == x.0).map_or((44.0, 1.0), |x| (x.3, x.4));
        let q = c["quality"].as_str().unwrap_or("alta");
        let bg = controles::tm().bg;
        Aspecto {
            fondo: [bg.r(), bg.g(), bg.b()], tono, sat, cx: cx.round(), cy: cy.round(), r, alfa,
            inclinacion: n("bhTilt", -6.0),
            estrellas: (n("stars", 100.0) * 3.2 * (w * h / (e * e) / 748_000.0).clamp(1.0, 3.0)) as u32,
            lente: c["bhLens"] != false,
            resplandor: c["bhBloom"] != false,
            particulas: match q { "alta" => 900, "media" => 380, "off" => 500, _ => 0 },
        }
    }
}

/// Tamaño y lugar de la ventana entre una vez y otra (`window.json`).
struct Geometria {
    ancho: f64,
    alto: f64,
    maximizada: bool,
    pos: Option<(f64, f64)>,
}
impl Geometria {
    fn leer(root: &Path) -> Self {
        let v = datos::leer_json(&root.join("window.json")).unwrap_or(Value::Null);
        let n = |k: &str, d: f64, min: f64| v[k].as_f64().filter(|x| (min..10_000.0).contains(x)).unwrap_or(d);
        Self { ancho: n("w", 1100.0, 900.0), alto: n("h", 680.0, 560.0), maximizada: v["max"] == true, pos: v["x"].as_f64().zip(v["y"].as_f64()) }
    }
    fn guardar(w: &Window, root: &Path) {
        let (e, f) = (w.scale_factor(), root.join("window.json"));
        let v = if w.is_maximized() {
            // maximizada conserva el tamaño normal de antes
            let a = datos::leer_json(&f).unwrap_or(json!({}));
            json!({"w": a["w"], "h": a["h"], "x": a["x"], "y": a["y"], "max": true})
        } else {
            // minimizada, Windows da un lugar fuera de la pantalla
            let Some(p) = w.outer_position().ok().filter(|_| w.is_minimized() != Some(true)).map(|p| p.to_logical::<f64>(e)) else { return };
            let t = w.inner_size().to_logical::<f64>(e);
            json!({"w": t.width, "h": t.height, "x": p.x, "y": p.y, "max": false})
        };
        let _ = datos::guardar_json(&f, &v);
    }
    /// El lugar guardado, si sigue dentro de alguna pantalla.
    fn lugar(&self, el: &ActiveEventLoop) -> Option<(f64, f64)> {
        let (x, y) = self.pos?;
        el.available_monitors().any(|m| {
            let (e, p, t) = (m.scale_factor(), m.position(), m.size());
            let (qx, qy) = ((x + 60.0) * e, (y + 20.0) * e);
            qx >= p.x as f64 && qy >= p.y as f64 && qx < p.x as f64 + t.width as f64 && qy < p.y as f64 + t.height as f64
        }).then_some((x, y))
    }
}
