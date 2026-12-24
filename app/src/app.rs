//! Estado del launcher, avisos del núcleo y lo que se ve siempre: barra superior, menú lateral, avisos y ventanas.
use crate::anfitrion::Ev;
use crate::controles::*;
use crate::idioma::{self, t};
use crate::imagenes::Imagenes;
use crate::{ajustes, fuentes, icono, paginas, ventanas};
use egui::{pos2, vec2, Align, Align2, Color32, Context, FontId, Frame, Key, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use nova_core::error::Result;
use nova_core::{ipc, Core};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use winit::event_loop::EventLoopProxy;
use winit::window::ResizeDirection;

/// Lo que un hilo quiere hacer con la interfaz cuando termina.
pub type Hecho = Box<dyn FnOnce(&mut App) + Send>;
/// Resultado que una ventana espera de un hilo.
pub struct Espera<T> {
    rx: Receiver<T>,
    v: Option<T>,
}
impl<T> Espera<T> {
    pub fn ver(&mut self) -> Option<&mut T> {
        if self.v.is_none() {
            self.v = self.rx.try_recv().ok();
        }
        self.v.as_mut()
    }
    pub fn tomar(&mut self) -> Option<T> {
        self.ver();
        self.v.take()
    }
}

pub enum Orden {
    Mover,
    Borde(ResizeDirection),
    Minimizar,
    Maximizar,
    Cerrar,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pag {
    Inicio,
    Versiones,
    Mods,
    Servidores,
    Mundos,
    Instancias,
    Logros,
    Perfil,
    Estadisticas,
    Consola,
    Skin,
    Redes,
    Ayuda,
    Ajustes,
}
pub const PAGINAS: [(Pag, &str, &str); 14] = [
    (Pag::Inicio, "Inicio", "rocket"),
    (Pag::Versiones, "Versiones", "game"),
    (Pag::Mods, "Mods", "puzzle"),
    (Pag::Servidores, "Servidores", "server"),
    (Pag::Mundos, "Mundos", "globe"),
    (Pag::Instancias, "Instancias", "box"),
    (Pag::Logros, "Logros", "trophy"),
    (Pag::Perfil, "Perfil", "user"),
    (Pag::Estadisticas, "Estadísticas", "chart"),
    (Pag::Consola, "Consola", "term"),
    (Pag::Skin, "Skin", "skin"),
    (Pag::Redes, "Redes", "heart"),
    (Pag::Ayuda, "Ayuda", "help"),
    (Pag::Ajustes, "Ajustes", "gear"),
];
/// Alt + 1…8.
const TECLAS: [Pag; 8] = [Pag::Inicio, Pag::Versiones, Pag::Mods, Pag::Servidores, Pag::Instancias, Pag::Consola, Pag::Redes, Pag::Ajustes];
pub const CARGADORES: [&str; 4] = ["Vanilla", "Fabric", "Forge", "NeoForge"];
pub const TIPOS: [(&str, &str); 5] = [("all", "Todas"), ("release", "Release"), ("snapshot", "Snapshot"), ("old_beta", "Beta"), ("old_alpha", "Alpha")];
/// Color del agujero negro: clave, nombre, muestra, tono y saturación.
pub const AGUJEROS: [(&str, &str, &str, f32, f32); 7] = [
    ("dorado", "Dorado", "#ffb347", 44.0, 1.0),
    ("azul", "Azul", "#4fa8ff", 205.0, 1.0),
    ("violeta", "Violeta", "#9d6bff", 268.0, 0.95),
    ("rosa", "Rosa", "#ff6bb5", 328.0, 0.95),
    ("verde", "Verde", "#3ee08a", 140.0, 0.9),
    ("rojo", "Rojo", "#ff5252", 4.0, 1.0),
    ("blanco", "Blanco", "#f4f6fa", 0.0, 0.0),
];

#[derive(Clone, PartialEq)]
pub struct Sel {
    pub mc: String,
    pub ld: String,
    pub tipo: String,
    pub inst: String,
}
/// Versiones de Minecraft para las que hay cada cargador, según sus propios servidores.
#[derive(Default)]
pub struct Cargadores {
    f: Option<HashSet<String>>,
    g: Option<HashSet<String>>,
    n: Option<HashSet<String>>,
}
fn desde(v: &str, m: [u32; 3]) -> bool {
    let mut p = v.split('.').map(|x| x.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0));
    [p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0)] >= m
}
impl Cargadores {
    pub fn hay(&self, ld: &str, v: &str) -> bool {
        let n = v.starts_with(|c: char| c.is_ascii_digit());
        let en = |s: &Option<HashSet<String>>, m| s.as_ref().map_or(n && desde(v, m), |s| s.contains(v));
        match ld {
            "Vanilla" => true,
            "Fabric" => en(&self.f, [1, 14, 0]),
            "Forge" => n && desde(v, [1, 12, 0]) && self.g.as_ref().is_none_or(|s| s.contains(v)),
            "NeoForge" => en(&self.n, [1, 20, 2]),
            _ => false,
        }
    }
    fn cargar(c: &Core) -> Self {
        let set = |u: &str, f: &dyn Fn(&Value) -> HashSet<String>| c.red.json(u).ok().map(|v| f(&v)).filter(|s| !s.is_empty());
        Self {
            f: set("https://meta.fabricmc.net/v2/versions/game", &|v| v.as_array().into_iter().flatten().filter_map(|x| Some(x["version"].as_str()?.into())).collect()),
            g: set("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json", &|v| v["promos"].as_object().into_iter().flatten().filter_map(|(k, _)| Some(k.rsplit_once('-')?.0.into())).collect()),
            n: set("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge", &|v| v["versions"].as_array().into_iter().flatten().filter_map(Value::as_str).flat_map(de_neoforge).collect()),
        }
    }
}
/// `21.1.77` es para Minecraft 1.21.1; desde la 26 el número es el del propio juego.
fn de_neoforge(v: &str) -> Vec<String> {
    let p: Vec<u32> = v.split('.').map(|x| x.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect();
    let g = |i: usize| p.get(i).copied().unwrap_or(0);
    let (a, b, c) = (g(0), g(1), g(2));
    if a < 26 { vec![if b > 0 { format!("1.{a}.{b}") } else { format!("1.{a}") }] } else { vec![format!("{a}.{b}"), format!("{a}.{b}.{c}")] }
}

pub struct Linea {
    pub t: String,
    pub n: char,
}
fn nivel(l: &str) -> char {
    let pal = |p: &str| l.match_indices(p).any(|(i, _)| {
        let b = l.as_bytes();
        let sep = |c: Option<&u8>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_');
        sep(i.checked_sub(1).and_then(|j| b.get(j))) && sep(b.get(i + p.len()))
    });
    // «fabric-crash-report-info» es un módulo de Fabric API, no un fallo
    let fallo = ["Crash", "crash"].iter().any(|p| pal(p)) && !l.contains("-crash-");
    if l.starts_with("── ") {
        's'
    } else if l.trim_start().starts_with("at ") && l.starts_with(char::is_whitespace) || l.starts_with("Caused by") || l.contains("Exception") || l.trim_start().starts_with("... ") || ["ERROR", "FATAL", "SEVERE"].iter().any(|p| pal(p)) || fallo {
        'e'
    } else if pal("WARN") || pal("WARNING") {
        'w'
    } else if pal("DEBUG") || pal("TRACE") {
        'd'
    } else {
        'i'
    }
}

/// Pregunta de sí o no, o petición de un PIN, por encima de todo.
pub struct Pregunta {
    texto: String,
    pin: Option<String>,
    hecho: Option<Hacer<Option<String>>>,
}
pub type Hacer<T> = Box<dyn FnOnce(&mut App, T)>;

pub struct App {
    pub core: Arc<Core>,
    tx: Sender<Hecho>,
    rx: Receiver<Hecho>,
    proxy: EventLoopProxy<Ev>,
    pub ctx: Context,
    pub ordenes: Vec<Orden>,
    pub hueco: Option<Rect>,
    pub maximizada: bool,
    pub arrastrando: bool,
    soltados: Vec<String>,

    pub cfg: Value,
    pub total: u64,
    pub versiones: Vec<(String, String)>,
    pub vsrc: &'static str,
    pub cargadores: Cargadores,
    pub sel: Sel,
    pub tf: String,
    pub inst: Vec<Value>,
    pub ultimo: Value,
    pub noticias: Vec<paginas::Noticia>,
    pub noticias_mojang: bool,
    pub pag: Pag,
    pub estado: String,
    pub pct: Option<f32>,
    preparado: String,
    pub jugando: bool,
    pub corriendo: bool,
    pub dq: Value,
    pub consola: VecDeque<Linea>,
    pub img: Imagenes,
    pub p: paginas::Paginas,
    pub aj: ajustes::Estado,

    pub modal: Option<Box<dyn ventanas::Modal>>,
    sig_modal: Option<Box<dyn ventanas::Modal>>,
    cerrar_modal: bool,
    pregunta: Option<Pregunta>,
    paleta: Option<ventanas::Paleta>,
    pub perfiles: Value,
    selector: Option<ventanas::Selector>,
    menu_cuentas: bool,
    pub cuentas: ventanas::Cuentas,
    aviso: Option<(String, Option<f64>)>,
    retraso: Option<u64>,
    fuente: (String, bool, bool),
    /// Imagen o vídeo del menú de Nova que se ve también aquí.
    pub fondo_menu: Option<std::path::PathBuf>,
    pub upd: Value,
    /// Versión que se va a instalar sola y cuándo.
    cuenta_atras: Option<(String, f64)>,
    cuenta_vista: String,
    logros: VecDeque<(Value, Option<f64>)>,
    pub remota: Value,
}

fn por_defecto() -> Value {
    json!({"username": "Jugador", "ram": 4, "javaPath": "", "width": 1280, "height": 720, "fullscreen": false, "jvmArgs": "", "closeOnLaunch": false, "accent": "#2ee06f", "theme": "oscuro", "bh": "dorado",
        "font": "Segoe UI", "bold": false, "contrast": false, "rmotion": false, "quality": "alta", "gameMode": true, "modCheck": true, "conOpen": true, "optimize": true, "ramSet": false, "radius": 100, "panelAlpha": 60,
        "density": "normal", "navW": 76, "lsp": 0, "lh": 145, "notify": true, "accounts": [], "activeAccount": "", "seenVersion": "", "setupDone": false, "shortcuts": true, "listN": 150, "cb": "Ninguno", "dys": false,
        "navLabels": false, "bigTargets": false, "solid": false, "wsp": 0, "bhSize": 100, "bhSpeed": 100, "bhTilt": -6, "stars": 100, "bhLens": true, "bhBloom": true, "bhOther": true, "showNews": true, "showInst": true,
        "showStatus": true, "newsN": 4, "fps": 60, "pauseBlur": true, "dlLimit": 0, "lang": "auto", "instSort": "last", "prefetchOn": false, "gamePrio": "normal", "contGone": "",
        "discord": true, "cfKey": "", "autoBackup": true, "backupKeep": 8, "bgSync": false, "clips": false, "battery": "auto", "autoInstall": true, "channel": "estable", "lowRam": false, "myServers": [], "avisoVisto": "",
        "streamer": false, "stHead": true, "stSrv": true, "stIp": false, "stTime": true, "stVer": true, "stPos": "tl", "stScale": 100, "stColor": ""})
}

impl App {
    pub fn nueva(core: Arc<Core>, tx: Sender<Hecho>, rx: Receiver<Hecho>, proxy: EventLoopProxy<Ev>, ctx: &Context) -> Self {
        let img = {
            let (tx, p) = (std::sync::Mutex::new(tx.clone()), proxy.clone());
            Imagenes::nueva(core.clone(), move |k, i| {
                let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Box::new(move |a: &mut App| a.img.llego(&a.ctx, k, i)));
                let _ = p.send_event(Ev::Despertar);
            })
        };
        let mut a = App {
            tx, rx, proxy, ctx: ctx.clone(), ordenes: vec![], hueco: None, maximizada: false, arrastrando: false, soltados: vec![],
            cfg: por_defecto(), total: nova_core::sistema::ram_total_gb() as u64, versiones: vec![], vsrc: "carga", cargadores: Default::default(),
            sel: Sel { mc: "1.21.1".into(), ld: "Vanilla".into(), tipo: "release".into(), inst: String::new() },
            tf: "release".into(), inst: vec![], ultimo: Value::Null, noticias: vec![], noticias_mojang: false, pag: Pag::Inicio, estado: String::new(), pct: None, preparado: String::new(), jugando: false, corriendo: false,
            dq: Value::Null, consola: VecDeque::new(), img, p: Default::default(), aj: Default::default(), modal: None, sig_modal: None, cerrar_modal: false, pregunta: None, paleta: None, perfiles: Value::Null, selector: None,
            menu_cuentas: false, cuentas: Default::default(), aviso: None, retraso: None, fuente: Default::default(), fondo_menu: None, upd: Value::Null, cuenta_atras: None, cuenta_vista: String::new(), logros: VecDeque::new(), remota: Value::Null, core,
        };
        a.ver_perfiles();
        if a.perfiles["locked"] == true {
            a.leer_cfg();
            a.selector = Some(ventanas::Selector::nuevo(true));
        } else {
            a.cargar();
        }
        a
    }

    // ---- peticiones al núcleo ----
    /// Lo que solo lee o escribe un archivo pequeño se hace en el acto: así los cambios quedan siempre en orden.
    pub fn ya(&self, canal: &str, d: Value) -> Result<Value> {
        ipc::atender(&self.core, canal, &d)
    }
    /// Trabajo largo en otro hilo; `luego` se ejecuta de vuelta en la interfaz.
    pub fn tarea<T: Send + 'static>(&self, f: impl FnOnce(&Arc<Core>) -> T + Send + 'static, luego: impl FnOnce(&mut App, T) + Send + 'static) {
        let (c, tx, p) = (self.core.clone(), self.tx.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let r = f(&c);
            let _ = tx.send(Box::new(move |a: &mut App| luego(a, r)));
            let _ = p.send_event(Ev::Despertar);
        });
    }
    pub fn pide(&self, canal: &'static str, d: Value, luego: impl FnOnce(&mut App, Result<Value>) + Send + 'static) {
        self.tarea(move |c| ipc::atender(c, canal, &d), luego);
    }
    /// Lo mismo, pero el resultado lo recoge quien lo pide.
    pub fn espera<T: Send + 'static>(&self, f: impl FnOnce(&Arc<Core>) -> T + Send + 'static) -> Espera<T> {
        let (tx, rx) = channel();
        let (c, p) = (self.core.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f(&c));
            let _ = p.send_event(Ev::Despertar);
        });
        Espera { rx, v: None }
    }
    /// Pide algo y solo avisa si falla.
    pub fn orden(&self, canal: &'static str, d: Value) {
        self.pide(canal, d, |a, r| if let Err(e) = r { a.flash(e.msg) });
    }
    pub fn flash(&mut self, s: impl Into<String>) {
        self.aviso = Some((s.into(), None));
        self.ctx.request_repaint();
    }
    pub fn abre(&mut self, m: impl ventanas::Modal + 'static) {
        self.sig_modal = Some(Box::new(m));
        self.ctx.request_repaint();
    }
    pub fn cierra(&mut self) {
        self.cerrar_modal = true;
        self.ctx.request_repaint();
    }
    pub fn pregunta(&mut self, s: impl Into<String>, si: impl FnOnce(&mut App) + 'static) {
        self.pregunta = Some(Pregunta { texto: s.into(), pin: None, hecho: Some(Box::new(move |a, r| if r.is_some() { si(a) })) });
    }
    pub fn pide_pin(&mut self, s: impl Into<String>, f: impl FnOnce(&mut App, String) + 'static) {
        self.pregunta = Some(Pregunta { texto: s.into(), pin: Some(String::new()), hecho: Some(Box::new(move |a, r| if let Some(r) = r { f(a, r) })) });
    }

    // ---- ajustes ----
    pub fn guarda(&mut self, d: Value) {
        for (k, v) in d.as_object().into_iter().flatten() {
            self.cfg[k] = v.clone();
        }
        let l = d["dlLimit"].clone();
        if let Err(e) = self.ya("cfg:set", d) {
            self.flash(e.msg);
        }
        if !l.is_null() {
            let _ = self.ya("dq:limit", l);
        }
        self.aplicar();
    }
    pub fn aplicar(&mut self) {
        idioma::elegir(self.cfg["lang"].as_str().unwrap_or("auto"));
        aplicar(&self.ctx, &self.cfg);
        let f = (self.cfg["font"].as_str().unwrap_or("Segoe UI").to_string(), self.cfg["bold"] == true, self.cfg["dys"] == true);
        if f != self.fuente {
            fuentes::poner(&self.ctx, &f.0, f.1, f.2);
            self.fuente = f;
        }
        self.ctx.request_repaint();
    }
    fn leer_cfg(&mut self) {
        if let Ok(c) = self.ya("cfg:get", Value::Null) {
            self.cfg = por_defecto();
            self.cfg["lowRam"] = json!(self.total <= 8);
            for (k, v) in c.as_object().into_iter().flatten().filter(|x| !x.1.is_null()) {
                self.cfg[k] = v.clone();
            }
        }
        self.aplicar();
    }
    pub fn recomendada(&self) -> u64 {
        (self.total / 2).max(1)
    }
    pub fn cargar(&mut self) {
        self.leer_cfg();
        let l = &self.cfg["last"];
        if let (Some(mc), Some(ld)) = (l["mc"].as_str(), l["ld"].as_str().filter(|l| CARGADORES.contains(l))) {
            self.sel = Sel { mc: mc.into(), ld: ld.into(), tipo: l["type"].as_str().unwrap_or("release").into(), inst: l["inst"].as_str().unwrap_or("").into() };
            self.tf = self.sel.tipo.clone();
        }
        if self.cfg["ramSet"] != true {
            self.guarda(json!({"ram": self.recomendada(), "ramSet": true}));
        } else if self.cfg["ram"].as_u64().unwrap_or(4) > self.total {
            self.guarda(json!({"ram": self.total}));
        }
        self.leer_instancias();
        self.pedir_versiones();
        self.tarea(paginas::noticias, |a, r| (a.noticias, a.noticias_mojang) = r);
        self.leer_fondo();
        self.remota = self.ya("cfg:remote", Value::Null).unwrap_or_default();
        self.enlace_pendiente();
        // primera vez: idioma, luego la cuenta y después el asistente
        if self.cfg["_first"] == true {
            self.abre(ventanas::Idioma::default());
        } else {
            self.empezar();
        }
    }
    pub fn empezar(&mut self) {
        let vacias = self.cfg["accounts"].as_array().is_none_or(|a| a.iter().all(|x| x["type"] == "offline" && x["name"] == "Jugador"));
        if vacias {
            self.abre(ventanas::NuevaCuenta::nueva(true));
        } else {
            self.presentar();
        }
    }
    pub fn presentar(&mut self) {
        let v = env!("CARGO_PKG_VERSION");
        if self.cfg["_first"] == true && self.cfg["setupDone"] != true {
            self.guarda(json!({"setupDone": true, "seenVersion": v}));
            let w = ventanas::Asistente::nuevo(self);
            self.abre(w);
        } else if self.cfg["seenVersion"] != v {
            self.guarda(json!({"seenVersion": v}));
            self.abre(ventanas::Novedades);
        }
    }
    pub fn pedir_versiones(&mut self) {
        self.vsrc = "carga";
        self.pide("versions", Value::Null, |a, r| match r {
            Ok(v) => {
                a.versiones = v["v"].as_array().into_iter().flatten().filter_map(|x| Some((x["id"].as_str()?.to_string(), x["type"].as_str()?.to_string()))).collect();
                a.vsrc = "mojang";
            }
            Err(_) => a.vsrc = "error",
        });
        self.tarea(|c| Cargadores::cargar(c), |a, r| a.cargadores = r);
    }

    // ---- instancias y juego ----
    pub fn leer_instancias(&mut self) {
        match self.ya("inst:list", Value::Null) {
            Ok(Value::Array(l)) => self.inst = l,
            Ok(_) => {}
            Err(e) => self.flash(e.msg),
        }
        self.pide("world:last", Value::Null, |a, r| a.ultimo = r.unwrap_or(Value::Null));
    }
    pub fn instancia(&self, id: &str) -> Option<&Value> {
        self.inst.iter().find(|i| i["id"] == id)
    }
    pub fn elige(&mut self, mc: &str, tipo: &str, ld: Option<&str>, inst: &str) {
        self.sel.mc = mc.into();
        self.sel.tipo = tipo.into();
        self.sel.inst = inst.into();
        if let Some(l) = ld {
            self.sel.ld = l.into();
        }
        if !self.cargadores.hay(&self.sel.ld, mc) && inst.is_empty() {
            self.sel.ld = "Vanilla".into();
        }
        if self.tf != "all" {
            self.tf = tipo.into();
        }
        self.guarda_sel();
    }
    pub fn elige_inst(&mut self, i: &Value) {
        let s = |k: &str, d: &str| i[k].as_str().unwrap_or(d).to_string();
        self.elige(&s("mc", ""), &s("type", "release"), Some(&s("ld", "Vanilla")), &s("id", ""));
    }
    pub fn guarda_sel(&mut self) {
        let s = &self.sel;
        let d = json!({"last": {"mc": s.mc, "ld": s.ld, "type": s.tipo, "inst": s.inst}});
        self.guarda(d);
        if self.cfg["prefetchOn"] == true && !self.corriendo && !self.jugando {
            let s = self.sel.clone();
            let lv = self.instancia(&s.inst).map_or(Value::Null, |i| i["loaderVersion"].clone());
            // un momento de margen por si se está pasando de una versión a otra
            self.tarea(move |_| { std::thread::sleep(std::time::Duration::from_millis(1500)); s }, move |a, s| if a.sel == s && !a.corriendo && !a.jugando {
                a.pide("prep:run", json!({"mc": s.mc, "ld": s.ld, "type": s.tipo, "loaderVersion": lv.as_str().unwrap_or("")}), |_, _| {});
            });
        }
    }
    /// Instancia que ya coincide con lo elegido: la marcada, o la más jugada.
    fn coincide(&self) -> Option<&Value> {
        let ok = |i: &&Value| i["mc"] == *self.sel.mc && i["ld"].as_str().unwrap_or("Vanilla") == self.sel.ld;
        let n = |i: &Value, k: &str| i[k].as_u64().unwrap_or(0);
        self.inst.iter().filter(ok).max_by_key(|i| (i["id"] == *self.sel.inst, i["custom"] != true && i["manual"] != true, n(i, "lastPlayed"), n(i, "playMs")))
    }
    pub fn jugar(&mut self) {
        if self.jugando {
            return;
        }
        if let Some(i) = self.coincide() {
            let id = i["id"].as_str().unwrap_or("").to_string();
            return self.lanzar(&id, "");
        }
        let s = &self.sel;
        let n = json!({"name": format!("{} {}", s.ld, s.mc), "mc": s.mc, "ld": s.ld, "type": s.tipo});
        match self.ya("inst:save", n) {
            Ok(i) => {
                self.leer_instancias();
                self.lanzar(i["id"].as_str().unwrap_or(""), "");
            }
            Err(e) => self.flash(e.msg),
        }
    }
    pub fn lanzar(&mut self, id: &str, mundo: &str) {
        self.lanzar_en(id, json!({"world": mundo}));
    }
    /// Revisa los mods (si está activado) y abre Minecraft. `en`: mundo o servidor al que entrar.
    pub fn lanzar_en(&mut self, id: &str, mut en: Value) {
        if self.jugando {
            return;
        }
        // con Mayús al pulsar Jugar se abre sin el menú de Nova
        if self.ctx.input(|i| i.modifiers.shift) {
            en["safe"] = json!(true);
        }
        self.jugando = true;
        let id = id.to_string();
        if self.cfg["modCheck"] == false {
            return self.abrir_juego(id, en);
        }
        let i = id.clone();
        self.tarea(move |c| ipc::atender(c, "mods:precheck", &json!({"id": i})), move |a, r| {
            let hay = r.as_ref().is_ok_and(|r| ["problems", "missing"].iter().any(|k| r[k].as_array().is_some_and(|l| !l.is_empty())));
            if hay {
                a.jugando = false;
                a.abre(ventanas::Revision::nueva(id, en, r.unwrap_or_default()));
            } else {
                a.abrir_juego(id, en);
            }
        });
    }
    pub fn abrir_juego(&mut self, id: String, en: Value) {
        self.jugando = true;
        self.cuenta_atras = None;
        let mut d = en;
        d["id"] = json!(id);
        if d["safe"] == true {
            self.flash("Se abrirá sin el menú de Nova (modo seguro)");
        }
        self.pide("play", d, |a, r| {
            a.jugando = false;
            if let Err(e) = r {
                a.flash(e.msg);
            }
        });
    }
    pub fn cuenta(&self) -> Value {
        let l = self.cfg["accounts"].as_array().cloned().unwrap_or_default();
        l.iter().find(|a| a["id"] == self.cfg["activeAccount"]).or(l.first()).cloned().unwrap_or(json!({"type": "offline", "name": self.cfg["username"]}))
    }
    pub fn pon_cuentas(&mut self, r: Value) {
        self.cfg["accounts"] = r["accounts"].clone();
        self.cfg["activeAccount"] = r["active"].clone();
        self.cfg["username"] = self.cuenta()["name"].clone();
    }
    pub fn ver_perfiles(&mut self) {
        self.perfiles = self.ya("perfiles:list", Value::Null).unwrap_or(Value::Null);
    }
    pub fn gestionar_perfiles(&mut self) {
        self.ver_perfiles();
        self.selector = None;
        self.abre(ventanas::Perfiles::default());
    }
    pub fn quita_selector(&mut self) {
        self.selector = None;
    }
    pub fn mods_de(&mut self, id: &str) {
        if let Some(m) = ventanas::Gestor::nuevo(self, id) {
            self.abre(m);
        }
    }
    pub fn opciones_de(&mut self, id: &str) {
        if let Some(m) = ventanas::Opciones::nueva(self, id) {
            self.abre(m);
        }
    }
    pub fn ve(&mut self, p: Pag) {
        self.pag = p;
        self.p.abierto = false;
        paginas::entrar(self, p);
        self.ctx.request_repaint();
    }
    pub fn ayuda(&mut self, id: &str) {
        self.p.ayuda.abrir(id);
        self.cierra();
        self.ve(Pag::Ayuda);
    }
    pub fn enlace(&mut self, u: &str) {
        self.orden("open", json!(u));
    }

    /// Fondo del menú de Nova, si se ha elegido verlo también en el launcher.
    pub fn leer_fondo(&mut self) {
        if self.cfg["bgSync"] != true {
            self.fondo_menu = None;
            return;
        }
        self.pide("nmenu:bg", Value::Null, |a, r| {
            a.fondo_menu = r.ok().and_then(|v| v.as_str().map(std::path::PathBuf::from)).filter(|p| crate::foto::vale(p));
        });
    }
    /// Un enlace `nova://` con el que se ha abierto el programa, o que ha traído otra copia.
    pub fn enlace_pendiente(&mut self) {
        let f = self.core.root.join(crate::anfitrion::ENLACE);
        let de_otra = std::fs::read_to_string(&f).ok();
        let _ = std::fs::remove_file(f);
        let l = de_otra.or_else(|| self.ya("pack:pending", Value::Null).ok().and_then(|v| v.as_str().map(String::from)));
        if let Some(l) = l {
            let m = crate::mas_ventanas::Anadir::de_enlace(self, l);
            self.abre(m);
        }
    }
    pub fn instalar_version(&mut self) {
        self.cuenta_atras = None;
        if self.corriendo || self.jugando {
            return self.flash("Cierra Minecraft para instalar la actualización");
        }
        self.flash("Cerrando el launcher para instalar la actualización…");
        self.orden("upd:install", Value::Null);
    }
    fn actualizacion(&mut self, d: Value) {
        let v = d["v"].as_str().unwrap_or("").to_string();
        let lista = d["s"] == "ready";
        self.upd = d;
        if !lista || self.cuenta_vista == v {
            return;
        }
        self.cuenta_vista = v.clone();
        if self.cfg["autoInstall"] != false && !self.corriendo && !self.jugando {
            self.cuenta_atras = Some((v, f64::NAN));
        } else {
            self.flash(format!("Actualización lista: Nova Launcher {v}"));
        }
    }
    // ---- avisos del núcleo ----
    /// Aplica lo que han terminado los hilos. Devuelve cuántos ms puede esperar la pantalla (0 = pintar ya).
    pub fn recoger(&mut self) -> Option<u64> {
        self.retraso = None;
        while let Ok(f) = self.rx.try_recv() {
            let antes = self.retraso.take();
            f(self);
            // un aviso corriente no toca `retraso`: hay que pintar ya
            let este = self.retraso.unwrap_or(0);
            self.retraso = Some(antes.map_or(este, |a| a.min(este)));
        }
        if !self.soltados.is_empty() {
            let l = std::mem::take(&mut self.soltados);
            self.pide("drop:inspect", json!(l), |a, r| match r {
                Ok(v) if v.as_array().is_some_and(|l| !l.is_empty()) => {
                    let m = ventanas::Soltados::nuevo(a, v);
                    a.abre(m);
                }
                Ok(_) => a.flash("Suelta archivos, no carpetas"),
                Err(e) => a.flash(e.msg),
            });
        }
        self.retraso.filter(|x| *x < u64::MAX)
    }
    pub fn aviso(&mut self, canal: &str, d: Value) {
        match canal {
            "log" => {
                for l in d.as_str().unwrap_or("").lines().filter(|l| !l.trim().is_empty()) {
                    // una línea descomunal solo estorba
                    self.consola.push_back(Linea { n: nivel(l), t: l.chars().take(2000).map(|c| if c == '\t' { ' ' } else { c }).collect() });
                }
                if self.consola.len() > 5000 {
                    self.consola.drain(..500);
                }
                self.p.consola.cambio();
                self.retraso = Some(if self.pag == Pag::Consola { 250 } else { u64::MAX });
            }
            "status" => {
                self.estado = d.as_str().unwrap_or("").into();
                self.retraso = Some(50);
            }
            "progress" => {
                self.pct = d["total"].as_f64().filter(|t| *t > 0.0).map(|t| (d["task"].as_f64().unwrap_or(0.0) / t) as f32);
                self.retraso = Some(60);
            }
            "dq" => {
                self.dq = d;
                self.retraso = Some(60);
            }
            "running" => {
                self.corriendo = d != 0;
                if self.corriendo && self.cfg["conOpen"] != false {
                    self.ve(Pag::Consola);
                }
                if !self.corriendo {
                    self.leer_instancias();
                }
            }
            "crash" => self.abre(ventanas::Fallo(d)),
            "prep" => self.preparando(&d),
            "bk:auto" => self.flash(format!("Copia de los mundos de «{}» hecha ✓", d["name"].as_str().unwrap_or(""))),
            "shot:new" => {
                if d["file"].as_str().is_some_and(|f| f.ends_with(".mp4")) {
                    self.flash("Clip guardado ✓ Está en Instancias → Capturas");
                }
                self.p.mas.capturas_viejas = true;
            }
            "nav" => ajustes::ir(self, "nmenu"),
            "acc:switched" => {
                self.pon_cuentas(d);
                self.ve(self.pag);
            }
            "logro:unlock" => {
                self.logros.push_back((d, None));
                if matches!(self.pag, Pag::Logros | Pag::Perfil) {
                    crate::mas::cargar(self, self.pag);
                }
            }
            "bench:done" => {
                self.p.mas.banco = Some(d);
                self.flash("Prueba de rendimiento terminada");
            }
            "discord:state" => {}
            "upd:state" => self.actualizacion(d),
            "cfg:remote" => self.remota = d,
            _ => {}
        }
    }
    fn preparando(&mut self, d: &Value) {
        if self.jugando {
            return;
        }
        let mc = d["mc"].as_str().unwrap_or("");
        let pct = d["pct"].as_u64().unwrap_or(0);
        let (s, p) = match d["state"].as_str().unwrap_or("") {
            "start" => (format!("Preparando Minecraft {mc} en segundo plano…"), Some(0.0)),
            "progress" => (format!("Preparando Minecraft {mc} · {pct}%"), Some(pct as f32 / 100.0)),
            "done" if mc == self.sel.mc => (format!("Listo: Minecraft {mc} se abrirá al instante ✓"), Some(1.0)),
            "error" | "done" | "offline" => (String::new(), None),
            _ => return,
        };
        if s.is_empty() && self.estado != self.preparado {
            return;
        }
        (self.estado, self.preparado, self.pct) = (s.clone(), s.clone(), p);
        if d["state"] == "done" {
            self.tarea(move |_| std::thread::sleep(std::time::Duration::from_millis(4500)), move |a, ()| if a.estado == s {
                a.estado.clear();
                a.pct = None;
            });
        }
    }
    pub fn soltar(&mut self, f: &Path) {
        self.arrastrando = false;
        if self.modal.is_none() && self.selector.is_none() {
            self.soltados.push(f.to_string_lossy().into_owned());
        }
    }

    // ---- fondo ----
    pub fn fps(&self, foco: bool) -> u32 {
        let c = &self.cfg;
        if self.pag != Pag::Inicio || self.hueco.is_none() || c["quality"] == "off" || c["rmotion"] == true || (self.corriendo && c["gameMode"] != false) || c["bhSpeed"].as_f64() == Some(0.0) || self.modal.is_some() || self.selector.is_some() {
            return 0;
        }
        if !foco && c["pauseBlur"] != false { 15 } else { c["fps"].as_u64().unwrap_or(60).clamp(15, 60) as u32 }
    }
    pub fn velocidad(&self) -> f32 {
        self.cfg["bhSpeed"].as_f64().unwrap_or(100.0) as f32 / 100.0
    }

    // ---- pantalla ----
    pub fn ui(&mut self, ui: &mut Ui) {
        let todo = ui.max_rect();
        let libre = self.modal.is_none() && self.selector.is_none() && self.pregunta.is_none();
        self.teclas(libre);
        self.bordes(ui, todo);
        let barra = Rect::from_min_size(todo.min, vec2(todo.width(), 40.0));
        let c = &self.cfg;
        let ancho = c["navW"].as_f64().unwrap_or(76.0).clamp(60.0, 110.0) as f32;
        let ancho = if c["navLabels"] == true { ancho.max(104.0) } else { ancho };
        let nav = Rect::from_min_max(pos2(todo.left(), barra.bottom()), pos2(todo.left() + ancho, todo.bottom()));
        let cuerpo = Rect::from_min_max(pos2(nav.right(), barra.bottom()), todo.max);
        self.hueco = None;
        ui.scope_builder(UiBuilder::new().max_rect(cuerpo).id_salt("cuerpo"), |ui| {
            ui.set_clip_rect(cuerpo);
            paginas::ui(self, ui);
        });
        ui.painter().rect_filled(nav, 0.0, panel(0.0));
        ui.scope_builder(UiBuilder::new().max_rect(nav).id_salt("nav"), |ui| self.lateral(ui));
        ui.painter().rect_filled(barra, 0.0, panel(0.1));
        ui.painter().hline(barra.x_range(), barra.bottom(), Stroke::new(1.0, tm().l));
        ui.scope_builder(UiBuilder::new().max_rect(barra).id_salt("barra"), |ui| self.superior(ui));

        let ctx = ui.ctx().clone();
        if self.menu_cuentas {
            let r = egui::Area::new(egui::Id::unique("cuentas")).order(egui::Order::Foreground).fixed_pos(pos2(todo.right() - 470.0, 46.0)).constrain(true).show(&ctx, |ui| {
                caja_flotante(16.0).show(ui, |ui| {
                    ui.set_width(276.0);
                    etiqueta(ui, "Cuentas");
                    ventanas::cuentas(self, ui);
                });
            }).response;
            if self.modal.is_some() || self.pregunta.is_none() && ctx.input(|i| i.pointer.any_pressed()) && !r.contains_pointer() && ctx.pointer_interact_pos().is_some_and(|p| p.y > 40.0) {
                self.menu_cuentas = false;
            }
        }
        self.ventana(&ctx);
        if let Some(mut s) = self.selector.take() {
            if s.ui(self, &ctx) && self.selector.is_none() && self.modal.is_none() && self.sig_modal.is_none() {
                self.selector = Some(s);
            }
        }
        if let Some(mut p) = self.paleta.take() {
            if p.ui(self, &ctx) {
                self.paleta = Some(p);
            }
        }
        self.descargas(&ctx, todo);
        self.preguntar(&ctx);
        self.avisos(&ctx, todo);
        self.avisar_logro(&ctx);
        self.contar(&ctx);
        if self.arrastrando {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("soltar")));
            p.rect_filled(todo, 0.0, Color32::from_black_alpha(190));
            p.rect_stroke(todo.shrink(24.0), redondeo(22.0), Stroke::new(2.0, tm().ac), StrokeKind::Inside);
            icono::pintar(&p, todo.center() - vec2(0.0, 44.0), 40.0, "dl", tm().ac);
            p.text(todo.center(), Align2::CENTER_CENTER, t("Suelta aquí para instalar"), FontId::new(20.0, negrita()), tm().tx);
            p.text(todo.center() + vec2(0.0, 28.0), Align2::CENTER_CENTER, t("Mods (.jar), modpacks (.mrpack) y packs (.zip)"), FontId::proportional(13.0), tm().m);
        }
        self.img.podar(ctx.input(|i| i.time));
    }

    fn teclas(&mut self, libre: bool) {
        let ctx = self.ctx.clone();
        if self.pregunta.is_some() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            // dentro de un campo, la primera pulsación solo sale de él
            if ctx.egui_wants_keyboard_input() && self.paleta.is_none() {
                ctx.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
            } else if self.paleta.take().is_none() {
                if self.p.abierto || self.menu_cuentas {
                    (self.p.abierto, self.menu_cuentas) = (false, false);
                } else if self.selector.as_ref().is_some_and(|s| !s.obligado) {
                    self.selector = None;
                } else if self.modal.as_ref().is_some_and(|m| !m.obligada()) {
                    self.cierra();
                }
            }
        }
        if self.cfg["shortcuts"] == false || !libre {
            return;
        }
        let n = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8];
        if let Some(i) = ctx.input_mut(|i| n.iter().position(|k| i.consume_key(egui::Modifiers::ALT, *k))) {
            self.ve(TECLAS[i]);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::Enter)) {
            self.ve(Pag::Inicio);
            self.jugar();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, Key::K)) {
            self.paleta = if self.paleta.is_some() { None } else { Some(Default::default()) };
        }
    }

    /// La ventana no tiene marco: los bordes se arrastran desde aquí.
    fn bordes(&mut self, ui: &mut Ui, q: Rect) {
        if self.maximizada {
            return;
        }
        let Some(p) = ui.ctx().pointer_hover_pos().filter(|_| !ui.ctx().egui_is_using_pointer()) else { return };
        let (n, s, o, e) = (p.y < 5.0, p.y > q.bottom() - 5.0, p.x < 5.0, p.x > q.right() - 5.0);
        use egui::CursorIcon as C;
        use ResizeDirection as D;
        let (d, c) = match (n, s, o, e) {
            (true, _, true, _) => (D::NorthWest, C::ResizeNwSe),
            (true, _, _, true) => (D::NorthEast, C::ResizeNeSw),
            (_, true, true, _) => (D::SouthWest, C::ResizeNeSw),
            (_, true, _, true) => (D::SouthEast, C::ResizeNwSe),
            (true, ..) => (D::North, C::ResizeVertical),
            (_, true, ..) => (D::South, C::ResizeVertical),
            (_, _, true, _) => (D::West, C::ResizeHorizontal),
            (_, _, _, true) => (D::East, C::ResizeHorizontal),
            _ => return,
        };
        // por encima de todo, para que el borde gane a lo que haya debajo
        egui::Area::new(egui::Id::unique("borde")).order(egui::Order::Tooltip).fixed_pos(p - vec2(4.0, 4.0)).constrain(false).show(ui.ctx(), |ui| {
            let r = ui.allocate_response(vec2(8.0, 8.0), Sense::drag()).on_hover_cursor(c);
            if r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
                self.ordenes.push(Orden::Borde(d));
            }
        });
    }

    fn superior(&mut self, ui: &mut Ui) {
        let q = ui.max_rect();
        let r = ui.interact(q, ui.scope_id().with("mover"), Sense::click_and_drag());
        if r.double_clicked() {
            self.ordenes.push(Orden::Maximizar);
        } else if r.drag_started_by(egui::PointerButton::Primary) {
            self.ordenes.push(Orden::Mover);
        }
        icono::logo(ui.painter(), pos2(q.left() + 26.0, q.center().y), 22.0, tm().ac);
        ui.scope_builder(UiBuilder::new().max_rect(q.shrink2(vec2(46.0, 0.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
            dato(ui, "Nova Launcher", 13.0, tm().tx, true);
            dato(ui, "›", 13.0, tm().m, false);
            let n = if self.pag == Pag::Inicio { "Launchpad" } else { PAGINAS.iter().find(|x| x.0 == self.pag).map_or("", |x| x.1) };
            texto(ui, n, 13.0, tm().m, false);
        });
        ui.scope_builder(UiBuilder::new().max_rect(q).layout(Layout::right_to_left(Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, n) in ["Cerrar", "Maximizar", "Minimizar"].into_iter().enumerate() {
                let (b, r) = ui.allocate_exact_size(vec2(46.0, 40.0), Sense::click());
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t(n)));
                if r.hovered() {
                    ui.painter().rect_filled(b, 0.0, if k == 0 { Color32::from_rgb(0xe8, 0x11, 0x23) } else { Color32::from_white_alpha(20) });
                }
                let (c, s) = (b.center(), Stroke::new(1.2, if r.hovered() { Color32::WHITE } else { tm().m }));
                match k {
                    0 => {
                        ui.painter().line_segment([c - vec2(5.0, 5.0), c + vec2(5.0, 5.0)], s);
                        ui.painter().line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s);
                    }
                    1 => drop(ui.painter().rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 2.0, s, StrokeKind::Middle)),
                    _ => drop(ui.painter().line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], s)),
                }
                if r.clicked() {
                    self.ordenes.push([Orden::Cerrar, Orden::Maximizar, Orden::Minimizar].into_iter().nth(k).unwrap_or(Orden::Cerrar));
                }
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add_space(6.0);
            let (c, s) = if self.corriendo { (tm().ac, "1 instancia en ejecución") } else { (tm().m, "0 instancias en ejecución") };
            texto(ui, s, 12.0, tm().m, false);
            let (p, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(p.center(), 3.5, c);
            ui.add_space(4.0);
            if self.upd["s"] == "ready" && mini(ui, "Reiniciar e instalar", Tipo::Principal) {
                self.instalar_version();
            }
            let a = self.cuenta();
            let n = a["name"].as_str().unwrap_or("").to_string();
            if self.pastilla(ui, &n, "Cambiar de cuenta", |s, ui, q| s.cara(ui, q, &a)) {
                self.menu_cuentas = !self.menu_cuentas;
            }
            if let Some(p) = self.perfiles["list"].as_array().and_then(|l| l.iter().find(|p| p["id"] == self.perfiles["me"])).cloned() {
                let n = p["name"].as_str().unwrap_or("").to_string();
                if self.pastilla(ui, &n, "Cambiar de perfil", |_, ui, q| inicial(ui.painter(), q, &n, color(p["color"].as_str().unwrap_or("")).unwrap_or(tm().ac))) {
                    self.ver_perfiles();
                    self.selector = Some(ventanas::Selector::nuevo(false));
                }
            }
        });
    }
    fn pastilla(&mut self, ui: &mut Ui, n: &str, ayuda: &str, pinta: impl FnOnce(&mut Self, &mut Ui, Rect)) -> bool {
        let g = ui.painter().layout_job(rico(n, 12.0, tm().tx, true));
        let (q, r) = ui.allocate_exact_size(vec2(g.size().x + 40.0, 28.0), Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {n}", t(ayuda))));
        ui.painter().rect(q, redondeo(14.0), tm().p2, Stroke::new(1.0, if r.hovered() || r.has_focus() { tm().ac } else { tm().l }), StrokeKind::Inside);
        pinta(self, ui, Rect::from_center_size(pos2(q.left() + 17.0, q.center().y), vec2(18.0, 18.0)));
        ui.painter().galley(pos2(q.left() + 31.0, q.center().y - g.size().y / 2.0), g, tm().tx);
        r.on_hover_text(t(ayuda)).clicked()
    }
    /// Cara de la cuenta: la de Microsoft por su nombre; sin conexión, la inicial.
    pub fn cara(&self, ui: &Ui, q: Rect, a: &Value) {
        let n = a["name"].as_str().unwrap_or("?");
        let ok = a["type"] == "microsoft" && self.img.pintar(ui.painter(), q, &format!("https://minotar.net/avatar/{n}/64"), 4.0, Color32::WHITE);
        if !ok {
            inicial(ui.painter(), q, n, tm().ac);
        }
    }

    fn lateral(&mut self, ui: &mut Ui) {
        let q = ui.max_rect();
        ui.painter().vline(q.right(), q.y_range(), Stroke::new(1.0, tm().l));
        let nombres = self.cfg["navLabels"] == true;
        // si la ventana es baja, primero se juntan y después se desplazan
        let n = PAGINAS.len() as f32 + 1.0;
        let (min, max) = if nombres { (47.0, 66.0) } else { (36.0, 54.0) };
        let paso = ((q.height() - 20.0) / n).clamp(min, max);
        let alto = paso - if nombres { 4.0 } else { 3.0 };
        let pon = |ui: &mut Ui, y: f32, n: &str, ic: &str, on: bool| {
            let c = Rect::from_center_size(pos2(q.center().x, y + alto / 2.0), vec2(if nombres { q.width() - 8.0 } else { 48.0 }, alto));
            let r = ui.interact(c, ui.scope_id().with(n), Sense::click());
            let tr = t(n);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &tr));
            let g = tm();
            if on || r.hovered() || r.has_focus() {
                ui.painter().rect_filled(c, redondeo(14.0), if on { g.ac.gamma_multiply(0.16) } else { Color32::from_white_alpha(14) });
            }
            if on {
                ui.painter().rect_filled(Rect::from_center_size(pos2(q.left() + 2.0, c.center().y), vec2(4.0, 24.0)), 2.0, g.ac);
            }
            let col = if on { g.ac } else if r.hovered() { g.tx } else { g.m };
            icono::pintar(ui.painter(), c.center() - vec2(0.0, if nombres { 9.0 } else { 0.0 }), 21.0, ic, col);
            if nombres {
                ui.painter().text(c.center() + vec2(0.0, 17.0), Align2::CENTER_CENTER, &tr, FontId::proportional(10.5), col);
            }
            if nombres { r.clicked() } else { r.on_hover_text(tr).clicked() }
        };
        let mut ir = None;
        egui::ScrollArea::vertical().id_salt("nav").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            let (c, _) = ui.allocate_exact_size(vec2(q.width(), (n * paso + 20.0).max(q.height())), Sense::hover());
            let (y0, fin) = (c.top() + 10.0, c.bottom() - 10.0 - paso);
            for (k, (p, n, ic)) in PAGINAS[..PAGINAS.len() - 1].iter().enumerate() {
                if pon(ui, y0 + k as f32 * paso, n, ic, self.pag == *p) {
                    ir = Some(*p);
                }
            }
            if pon(ui, fin - paso, "Añadir cuenta", "addacc", false) {
                self.abre(ventanas::NuevaCuenta::nueva(false));
            }
            if pon(ui, fin, "Ajustes", "gear", self.pag == Pag::Ajustes) {
                ir = Some(Pag::Ajustes);
            }
        });
        if let Some(p) = ir {
            self.ve(p);
        }
    }

    #[cfg(test)]
    pub fn sin_pendientes(&mut self) {
        self.sig_modal = None;
        self.cerrar_modal = false;
    }
    fn ventana(&mut self, ctx: &Context) {
        if let Some(mut m) = self.modal.take() {
            let q = ctx.content_rect();
            let r = egui::Modal::new(egui::Id::unique("ventana")).backdrop_color(Color32::from_black_alpha(165)).frame(caja_flotante(20.0)).show(ctx, |ui| {
                ui.set_width(m.ancho().min(q.width() - 80.0));
                egui::ScrollArea::vertical().id_salt(m.titulo()).max_height(q.height() - 110.0).min_scrolled_height(q.height() - 110.0).show(ui, |ui| {
                    // sitio para la barra de desplazamiento
                    ui.set_width(ui.available_width());
                    m.ui(self, ui);
                });
            });
            let fuera = r.backdrop_response.clicked() && !m.obligada();
            if !(std::mem::take(&mut self.cerrar_modal) || fuera || self.sig_modal.is_some()) {
                self.modal = Some(m);
            }
        }
        self.cerrar_modal = false;
        if let Some(m) = self.sig_modal.take() {
            self.modal = Some(m);
            ctx.request_repaint();
        }
    }

    fn preguntar(&mut self, ctx: &Context) {
        let Some(mut p) = self.pregunta.take() else { return };
        let mut fin = None;
        egui::Area::new(egui::Id::unique("pregunta-fondo")).order(egui::Order::Foreground).fixed_pos(pos2(0.0, 0.0)).show(ctx, |ui| {
            let q = ctx.content_rect();
            ui.allocate_response(q.size(), Sense::click());
            ui.painter().rect_filled(q, 0.0, Color32::from_black_alpha(150));
        });
        let r = egui::Area::new(egui::Id::unique("pregunta")).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            caja_flotante(18.0).show(ui, |ui| {
                ui.set_width(380.0);
                texto(ui, &p.texto, 14.0, tm().tx, true);
                if let Some(v) = &mut p.pin {
                    let r = campo_de(ui, "pin", v, "••••", 380.0, 4, true);
                    v.retain(|c| c.is_ascii_digit());
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                }
                pie(ui, |ui| {
                    if principal(ui, "Aceptar") {
                        fin = Some(true);
                    }
                    if boton(ui, "Cancelar") {
                        fin = Some(false);
                    }
                });
            });
        });
        ctx.move_to_top(r.response.layer_id);
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                fin = Some(false);
            } else if i.key_pressed(Key::Enter) && p.pin.is_some() {
                fin = Some(true);
            }
        });
        match fin {
            Some(si) => if let Some(f) = p.hecho.take() {
                f(self, si.then(|| p.pin.unwrap_or_default()));
                ctx.request_repaint();
            },
            None => self.pregunta = Some(p),
        }
    }

    fn descargas(&mut self, ctx: &Context, todo: Rect) {
        let n = self.dq["active"].as_u64().unwrap_or(0);
        if n == 0 {
            return;
        }
        let pausa = self.dq["paused"] == true;
        egui::Area::new(egui::Id::unique("descargas")).order(egui::Order::Foreground).anchor(Align2::RIGHT_BOTTOM, vec2(-20.0, -18.0)).show(ctx, |ui| {
            caja_flotante(12.0).show(ui, |ui| {
                ui.set_max_width(todo.width() - 60.0);
                ui.horizontal(|ui| {
                    cuadro(ui, "dl", tm().ac, 36.0);
                    ui.allocate_ui_with_layout(vec2(220.0, 38.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(220.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        texto(ui, if pausa { "Descarga en pausa" } else { "Descargando…" }, 13.0, tm().tx, true);
                        let (v, e) = (self.dq["speed"].as_f64().unwrap_or(0.0), self.dq["eta"].as_f64().unwrap_or(0.0));
                        let s = if pausa { format!("{n} {}", t("en cola")) } else { format!("{n} {} · {}{}", t("en curso"), velocidad(v), if e > 0.0 { format!(" · {} {}", t("faltan"), falta(e)) } else { String::new() }) };
                        corto(ui, &s, 12.0, tm().m, false);
                    });
                    let mut l = format!("{}", self.dq["limit"].as_f64().unwrap_or(0.0));
                    if selector(ui, "dql", &mut l, &LIMITES.map(|x| (x.0.into(), x.1.into())), 110.0) {
                        let v = l.parse::<f64>().unwrap_or(0.0);
                        self.guarda(json!({"dlLimit": v}));
                    }
                    if mini(ui, if pausa { "Reanudar" } else { "Pausar" }, Tipo::Normal) {
                        self.orden("dq:pause", json!(!pausa));
                    }
                    if mini(ui, "Cancelar", Tipo::Peligro) {
                        self.pregunta("¿Cancelar las descargas en curso? Lo ya descargado se conserva.", |a| a.orden("dq:cancel", Value::Null));
                    }
                });
            });
        });
    }

    fn avisos(&mut self, ctx: &Context, todo: Rect) {
        let Some((s, fin)) = &mut self.aviso else { return };
        // cuenta desde que se ve: el reloj de la interfaz está parado mientras no se pinta
        let ahora = ctx.input(|i| i.time);
        let fin = *fin.get_or_insert(ahora + 4.6);
        let queda = fin - ahora;
        if queda <= 0.0 {
            self.aviso = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(queda));
        let y = if self.dq["active"].as_u64().unwrap_or(0) > 0 { -92.0 } else { -24.0 };
        egui::Area::new(egui::Id::unique("aviso")).order(egui::Order::Tooltip).interactable(false).anchor(Align2::CENTER_BOTTOM, vec2(0.0, y)).show(ctx, |ui| {
            caja_flotante(12.0).stroke(Stroke::new(1.0, tm().ac.gamma_multiply(0.6))).show(ui, |ui| {
                let mut j = rico(&t(s), 13.0, tm().tx, false);
                j.wrap.max_width = (todo.width() - 200.0).min(560.0);
                let g = ui.painter().layout_job(j);
                ui.add(egui::Label::new(g));
            });
        });
    }
    /// «Logro conseguido»: uno detrás de otro, arriba a la derecha.
    fn avisar_logro(&mut self, ctx: &Context) {
        let Some((d, fin)) = self.logros.front_mut() else { return };
        let ahora = ctx.input(|i| i.time);
        let plat = d["tier"] == "p";
        let queda = *fin.get_or_insert(ahora + if plat { 7.0 } else { 5.0 }) - ahora;
        if queda <= 0.0 {
            self.logros.pop_front();
            ctx.request_repaint();
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(queda));
        let (d, c) = (d.clone(), crate::mas::color_nivel(d["tier"].as_str().unwrap_or("")));
        egui::Area::new(egui::Id::unique("logro")).order(egui::Order::Tooltip).interactable(false).anchor(Align2::RIGHT_TOP, vec2(-20.0, 54.0)).show(ctx, |ui| {
            caja_flotante(14.0).stroke(Stroke::new(1.0, c)).show(ui, |ui| ui.horizontal(|ui| {
                cuadro(ui, "trophy", c, 40.0);
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    texto(ui, if plat { "¡Platino conseguido!" } else { "Logro conseguido" }, 11.5, c, true);
                    texto(ui, d["name"].as_str().unwrap_or(""), 14.0, tm().tx, true);
                    texto(ui, d["desc"].as_str().unwrap_or(""), 12.0, tm().m, false);
                });
            }));
        });
    }
    /// Cuenta atrás de 10 s antes de instalar sola una versión nueva.
    fn contar(&mut self, ctx: &Context) {
        let Some((v, fin)) = &mut self.cuenta_atras else { return };
        let ahora = ctx.input(|i| i.time);
        if fin.is_nan() {
            *fin = ahora + 10.0;
        }
        let queda = *fin - ahora;
        if queda <= 0.0 {
            return self.instalar_version();
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        let s = format!("Nova Launcher {v} se instalará y se reiniciará en {} s", queda.ceil());
        egui::Area::new(egui::Id::unique("cuenta-atras")).default_width(760.0).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0)).show(ctx, |ui| {
            caja_flotante(14.0).show(ui, |ui| ui.horizontal(|ui| {
                cuadro(ui, "refresh", tm().ac, 36.0);
                ui.allocate_ui_with_layout(vec2(370.0, 36.0), Layout::left_to_right(Align::Center), |ui| normal(ui, &s));
                if mini(ui, "Instalar ahora", Tipo::Principal) {
                    self.instalar_version();
                }
                if mini(ui, "Ahora no", Tipo::Normal) {
                    self.cuenta_atras = None;
                }
            }));
        });
    }
}


pub const LIMITES: [(&str, &str); 5] = [("0", "Sin límite"), ("1", "1 MB/s"), ("3", "3 MB/s"), ("10", "10 MB/s"), ("30", "30 MB/s")];
pub fn caja_flotante(m: f32) -> Frame {
    Frame::new().fill(mezcla(tm().p2, tm().p, 0.5)).stroke(Stroke::new(1.0, mezcla(tm().ac, tm().p2, 0.25))).corner_radius(redondeo(18.0)).inner_margin(m)
}

// ---- textos ----
pub fn tamano(b: u64) -> String {
    let b = b as f64;
    if b >= 1073741824.0 { format!("{:.2} GB", b / 1073741824.0) } else if b >= 1048576.0 { format!("{:.1} MB", b / 1048576.0) } else if b > 0.0 { format!("{} KB", (b / 1024.0).round().max(1.0)) } else { "0 KB".into() }
}
fn velocidad(b: f64) -> String {
    if b >= 1048576.0 { format!("{:.1} MB/s", b / 1048576.0) } else { format!("{:.0} KB/s", b / 1024.0) }
}
fn falta(s: f64) -> String {
    let s = s.round().max(1.0) as u64;
    match (s, s / 60) {
        (s, 0) => format!("{s} s"),
        (s, m) if m < 10 && s % 60 > 0 => format!("{m} min {} s", s % 60),
        (_, m) if m < 60 => format!("{m} min"),
        (_, m) if m % 60 > 0 => format!("{} h {} min", m / 60, m % 60),
        (_, m) => format!("{} h", m / 60),
    }
}
pub fn jugado(ms: u64) -> String {
    match ms / 60_000 {
        0 if ms > 0 => t("menos de 1 min"),
        m if m < 60 => format!("{m} min"),
        m if m % 60 > 0 => format!("{} h {} min", m / 60, m % 60),
        m => format!("{} h", m / 60),
    }
}
fn hace(ms: u64) -> String {
    let m = (nova_core::datos::ahora_ms().saturating_sub(ms) + 30_000) / 60_000;
    let (h, d) = ((m + 30) / 60, (m + 720) / 1440);
    if m < 1 { t("ahora mismo") } else if m < 60 { t(&format!("hace {m} min")) } else if h < 24 { t(&format!("hace {h} h")) } else if d < 30 { t(&if d == 1 { "hace 1 día".to_string() } else { format!("hace {d} días") }) } else { fecha(ms) }
}
pub fn linea_juego(i: &Value) -> String {
    let u = i["lastPlayed"].as_u64().unwrap_or(0);
    format!("{} {} · {}", t("Jugado"), jugado(i["playMs"].as_u64().unwrap_or(0)), if u > 0 { format!("{} {}", t("última vez"), hace(u)) } else { t("aún sin jugar") })
}
/// Día, mes y año (UTC) a partir de milisegundos.
pub fn fecha(ms: u64) -> String {
    let z = (ms / 86_400_000) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:02}/{:02}/{}", doy - (153 * mp + 2) / 5 + 1, m, yoe + era * 400 + i64::from(m <= 2))
}
/// `2024-08-21T…` → `21/08/2024`.
pub fn fecha_iso(s: &str) -> String {
    match (s.get(8..10), s.get(5..7), s.get(..4)) { (Some(d), Some(m), Some(a)) => format!("{d}/{m}/{a}"), _ => s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versiones_de_cargadores() {
        let c = Cargadores::default();
        assert!(c.hay("Fabric", "1.14") && !c.hay("Fabric", "1.13.2") && !c.hay("Fabric", "b1.7.3"));
        assert!(c.hay("NeoForge", "1.20.2") && !c.hay("NeoForge", "1.20.1") && c.hay("Vanilla", "a1.0"));
        assert_eq!(de_neoforge("21.1.77"), ["1.21.1"]);
        assert_eq!(de_neoforge("21.0.10-beta"), ["1.21"]);
        assert_eq!(de_neoforge("26.1.2.3"), ["26.1", "26.1.2"]);
    }
    #[test]
    fn niveles_de_la_consola() {
        for (l, n) in [("── Minecraft", 's'), ("[main/ERROR]: x", 'e'), ("\tat net.minecraft.X", 'e'), ("java.lang.NullPointerException", 'e'), ("[main/WARN]: x", 'w'), ("[x/DEBUG] y", 'd'), ("[main/INFO]: TERRORS", 'i'), ("   |-- fabric-crash-report-info-v1 0.2.29", 'i'), ("#@!@# Game crashed! Crash report saved to: C:/x/crash-reports/crash-1.txt", 'e')] {
            assert_eq!(nivel(l), n, "{l}");
        }
    }
    #[test]
    fn textos() {
        assert_eq!(fecha(0), "01/01/1970");
        assert_eq!(fecha(1_724_198_400_000), "21/08/2024");
        assert_eq!(fecha_iso("2024-08-21T10:00:00Z"), "21/08/2024");
        assert_eq!((falta(65.0), falta(3600.0), jugado(5_400_000)), ("1 min 5 s".into(), "1 h".into(), "1 h 30 min".into()));
        assert_eq!((tamano(0), tamano(10), tamano(1 << 30)), ("0 KB".into(), "1 KB".into(), "1.00 GB".into()));
    }
}
