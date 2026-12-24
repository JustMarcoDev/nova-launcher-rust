//! Ventanas del launcher: cuentas, perfiles, instancias, mods, avisos y asistentes.
use crate::app::*;
use crate::catalogo::{self as cat, Busca, Hit, Version};
use crate::controles::*;
use crate::idioma::{self, t};
use crate::{ajustes, icono, paginas};
use egui::{pos2, vec2, Align, Color32, Context, Key, Layout, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui};
use nova_core::error::{Error, Result};
use nova_core::ipc;
use serde_json::{json, Value};
use std::collections::HashSet;

pub trait Modal {
    fn titulo(&self) -> &'static str;
    fn ancho(&self) -> f32 {
        560.0
    }
    /// No se puede cerrar sin responder.
    fn obligada(&self) -> bool {
        false
    }
    fn ui(&mut self, a: &mut App, ui: &mut Ui);
}
pub const ANCHA: f32 = 760.0;
const ICONOS: [&str; 12] = ["box", "puzzle", "rocket", "game", "heart", "bolt", "orbit", "cup", "globe", "chip", "server", "code"];
const COLORES: [&str; 8] = ["#2ee06f", "#4fa8ff", "#a78bfa", "#f472b6", "#fb923c", "#facc15", "#f87171", "#94a3b8"];
const COLORES_PERFIL: [&str; 8] = ["#2ee06f", "#4fa8ff", "#ff9f2e", "#a78bfa", "#f472b6", "#22d3ee", "#f5c542", "#ef4444"];

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
pub fn lista(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |l| l)
}
pub fn cab(a: &mut App, ui: &mut Ui, ic: &str, c: Color32, tit: &str, sub: &str, cerrar: bool) {
    let mut x = false;
    let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
    cuadro_en(ui, Rect::from_min_size(q.min + vec2(0.0, 2.0), vec2(44.0, 44.0)), ic, c);
    let w = q.width() - 56.0 - 40.0;
    let g = |s: &str, tam: f32, c: Color32, n: bool| { let mut j = rico(s, tam, c, n); j.wrap = egui::text::TextWrapping::truncate_at_width(w); ui.painter().layout_job(j) };
    let (g1, g2) = (g(&t(tit), 16.5, tm().tx, true), g(&t(sub), 12.0, tm().m, false));
    let h = g1.size().y;
    let y = q.center().y - (h + g2.size().y) / 2.0;
    ui.painter().galley(pos2(q.left() + 56.0, y), g1, tm().tx);
    ui.painter().galley(pos2(q.left() + 56.0, y + h), g2, tm().m);
    if cerrar {
        x = boton_icono(&mut ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(q.right() - 32.0, q.top()), vec2(30.0, 30.0)))), "x", 30.0, tm().m, "Cerrar").clicked();
    }
    ui.add_space(14.0);
    if x {
        a.cierra();
    }
}
pub fn cab_inst(a: &mut App, ui: &mut Ui, i: &Value, tit: &str, sub: &str) {
    let ic = icono::conocido(s(i, "icon")).unwrap_or("box");
    cab(a, ui, ic, color(s(i, "color")).unwrap_or(tm().ac), tit, sub, true);
}
pub fn cerrar_pie(a: &mut App, ui: &mut Ui, n: &str) {
    pie(ui, |ui| if principal(ui, n) { a.cierra() });
}

// ---- Error al descargar ----
pub struct ErrorDescarga {
    tit: &'static str,
    que: String,
    msg: String,
    informe: String,
}
impl ErrorDescarga {
    /// El núcleo añade al final la ruta del informe: `… ‹informe: C:\…›`.
    pub fn nuevo(a: &App, tit: &'static str, que: &str, e: &Error) -> Self {
        let (msg, informe) = match e.msg.split_once("‹informe: ") {
            Some((m, f)) => (m.trim().to_string(), f.trim_end().trim_end_matches('›').to_string()),
            None => (e.msg.clone(), a.ya("err:log", json!({"kind": "descarga", "what": que, "message": e.msg})).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()),
        };
        Self { tit, que: que.into(), msg, informe }
    }
}
fn incidencia(a: &mut App, tit: &str, txt: &str) {
    // la dirección admite unos 7 000 caracteres
    let mk = |n: usize| format!("https://github.com/JustMarcoDev/nova-launcher-rust/issues/new?title={}&body={}", nova_core::red::cod(&tit.chars().take(120).collect::<String>()), nova_core::red::cod(&format!("**Nova Launcher Rust {}**\n\n```\n{}\n```\n\n_Cuenta aquí qué estabas haciendo cuando falló. Si puedes, adjunta el archivo del informe._", env!("CARGO_PKG_VERSION"), txt.chars().take(n).collect::<String>())));
    let mut n = 3000;
    while mk(n).len() > 7200 && n > 300 {
        n -= 300;
    }
    a.enlace(&mk(n));
}
impl Modal for ErrorDescarga {
    fn titulo(&self) -> &'static str { "error" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "info", ROJO, self.tit, &self.que, true);
        aviso(ui, ROJO, &self.msg);
        if !self.informe.is_empty() {
            suave(ui, "Se ha guardado un informe con los detalles:");
            dato(ui, &self.informe, 11.5, tm().m, false);
        }
        pie(ui, |ui| {
            if principal(ui, "Cerrar") {
                a.cierra();
            }
            let txt = format!("{}\n{}\n{}", self.tit, self.que, self.msg);
            if boton(ui, "Copiar") {
                paginas::copiar_texto(a, txt.clone(), "Copiado");
            }
            if boton(ui, "Reportar un error") {
                let inf = a.ya("err:text", json!(self.informe)).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
                incidencia(a, self.tit, &format!("{txt}\n\n{inf}"));
            }
            if !self.informe.is_empty() && boton(ui, "Abrir informe") {
                a.orden("log:open", json!(self.informe));
            }
        });
    }
}

// ---- Cuentas ----
#[derive(Default)]
pub struct Cuentas {
    nombre: String,
    error: String,
    pub entrando: bool,
}
fn entrar_microsoft(a: &mut App, luego: impl FnOnce(&mut App) + Send + 'static) {
    a.cuentas.entrando = true;
    a.cuentas.error.clear();
    a.pide("acc:login", Value::Null, |a, r| {
        a.cuentas.entrando = false;
        match r {
            Ok(v) if v["accounts"].is_array() => {
                a.pon_cuentas(v);
                luego(a);
            }
            Ok(v) => a.cuentas.error = s(&v, "error").into(),
            Err(e) => a.cuentas.error = e.msg,
        }
    });
}
/// Lista de cuentas con sus botones; se usa en el menú, en Ajustes y en el asistente.
pub fn cuentas(a: &mut App, ui: &mut Ui) {
    let l = a.cfg["accounts"].as_array().cloned().unwrap_or_default();
    let mut r: Option<Result<Value>> = None;
    ui.spacing_mut().item_spacing.y = 6.0;
    for c in &l {
        let on = c["id"] == a.cfg["activeAccount"];
        let d = format!("{}{}", if c["type"] == "microsoft" { "Microsoft" } else { "Offline" }, if on { format!(" · {}", t("en uso")) } else { String::new() });
        let mut quitar = false;
        let f = ui.push_id(s(c, "id"), |ui| Fila { alto: 50.0, on, clic: true, lado: 32.0, lineas: &[(s(c, "name"), 13.0, true), (&d, 11.5, false)], ..Default::default() }
            .ver(ui, |ui, q| a.cara(ui, q, c), |ui| quitar = l.len() > 1 && boton_icono(ui, "x", 26.0, tm().m, "Quitar esta cuenta").clicked())).inner;
        if quitar {
            let id = c["id"].clone();
            a.pregunta(format!("¿Quitar la cuenta «{}» del launcher?", s(c, "name")), move |a| match a.ya("acc:remove", id) { Ok(v) => a.pon_cuentas(v), Err(e) => a.cuentas.error = e.msg });
        } else if f.clicked() && !on {
            r = Some(a.ya("acc:switch", c["id"].clone()));
        }
    }
    let w = ui.available_width();
    campo_de(ui, "aon", &mut a.cuentas.nombre, "Nombre offline nuevo", w, 16, false);
    let botones = if w < 380.0 { Layout::top_down(Align::Min) } else { Layout::left_to_right(Align::Center) };
    ui.with_layout(botones, |ui| {
        if mini(ui, "Añadir offline", Tipo::Normal) {
            r = Some(a.ya("acc:addOffline", json!(a.cuentas.nombre.trim())));
        }
        if si(ui, !a.cuentas.entrando, |ui| mini(ui, if a.cuentas.entrando { "Esperando a Microsoft…" } else { "Añadir cuenta de Microsoft" }, Tipo::Principal)) {
            entrar_microsoft(a, |a| a.flash("Cuenta añadida ✓"));
        }
    });
    match r {
        Some(Ok(v)) => {
            a.pon_cuentas(v);
            a.cuentas = Cuentas::default();
        }
        Some(Err(e)) => a.cuentas.error = e.msg,
        None => {}
    }
    if !a.cuentas.error.is_empty() {
        texto(ui, &a.cuentas.error, 12.0, ROJO, false);
    }
}
pub struct CuentasV;
impl Modal for CuentasV {
    fn titulo(&self) -> &'static str { "cuentas" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "user", tm().ac, "Cuentas de Minecraft", "Cambia de cuenta aquí o desde tu nombre en la barra superior", true);
        cuentas(a, ui);
    }
}
/// «Añadir cuenta», y también el primer paso obligatorio la primera vez.
pub struct NuevaCuenta {
    primera: bool,
    ms: bool,
    nombre: String,
    foco: bool,
}
impl NuevaCuenta {
    pub fn nueva(primera: bool) -> Self {
        Self { primera, ms: false, nombre: String::new(), foco: true }
    }
}
impl Modal for NuevaCuenta {
    fn titulo(&self) -> &'static str { "nueva-cuenta" }
    fn obligada(&self) -> bool { self.primera }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        let p = self.primera;
        cab(a, ui, "user", tm().ac, if p { "Crea tu perfil" } else { "Añadir cuenta" }, if p { "Para jugar necesitas un perfil: elige cómo quieres entrar" } else { "Añade una cuenta de Minecraft al launcher" }, !p);
        etiqueta(ui, "Tipo de cuenta");
        if let Some(k) = chips(ui, [("off", "Offline".to_string(), true), ("ms", "Microsoft".to_string(), true)], if self.ms { "ms" } else { "off" }) {
            self.ms = k == "ms";
            a.cuentas.error.clear();
        }
        suave(ui, if self.ms { "Inicia sesión con tu cuenta oficial; el nombre sale de tu perfil de Minecraft" } else { "Sin conexión: juegas con cualquier nombre (sin servidores premium)" });
        let mut ya = false;
        if !self.ms {
            etiqueta(ui, "Nombre de usuario");
            let w = ui.available_width();
            let r = campo_de(ui, "aan", &mut self.nombre, "Steve", w, 16, false);
            if std::mem::take(&mut self.foco) {
                r.request_focus();
            }
            ya = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        }
        if !a.cuentas.error.is_empty() {
            texto(ui, &a.cuentas.error, 12.0, ROJO, false);
        }
        let hecho = move |a: &mut App| {
            a.cuentas = Cuentas::default();
            a.cierra();
            a.flash(if p { "Perfil creado ✓" } else { "Cuenta añadida ✓" });
            if p {
                a.presentar();
            }
        };
        let n = if a.cuentas.entrando { "Esperando a Microsoft…" } else if p { "Continuar" } else { "Añadir" };
        pie(ui, |ui| ya |= si(ui, !a.cuentas.entrando, |ui| principal(ui, n)));
        if ya && self.ms {
            entrar_microsoft(a, hecho);
        } else if ya {
            match a.ya("acc:addOffline", json!(self.nombre.trim())) {
                Ok(v) => {
                    // el nombre de fábrica solo estaba de relleno
                    let v = lista(&v["accounts"]).iter().find(|x| p && x["name"] == "Jugador" && x["id"] != v["active"]).and_then(|x| a.ya("acc:remove", x["id"].clone()).ok()).unwrap_or(v);
                    a.pon_cuentas(v);
                    hecho(a);
                }
                Err(e) => a.cuentas.error = e.msg,
            }
        }
    }
}

// ---- Primer arranque ----
#[derive(Default)]
pub struct Idioma(String);
impl Modal for Idioma {
    fn titulo(&self) -> &'static str { "idioma" }
    fn ancho(&self) -> f32 { 480.0 }
    fn obligada(&self) -> bool { true }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        if self.0.is_empty() {
            self.0 = idioma::del_sistema().into();
        }
        ui.vertical_centered(|ui| {
            let (q, _) = ui.allocate_exact_size(vec2(76.0, 76.0), Sense::hover());
            icono::logo(ui.painter(), q.center(), 72.0, tm().ac);
            dato(ui, "Nova Launcher", 22.0, tm().tx, true);
            dato(ui, "Idioma · Language · Langue · Sprache · Lingua", 12.0, tm().m, false);
        });
        ui.add_space(6.0);
        for f in idioma::IDIOMAS.chunks(2) {
            ui.columns(2, |c| for (ui, x) in c.iter_mut().zip(f) {
                if (Fila { alto: 44.0, on: self.0 == x.0, clic: true, lineas: &[(x.1, 13.0, self.0 == x.0)], ..Default::default() }).ver(ui, |_, _| {}, |_| {}).clicked() {
                    self.0 = x.0.into();
                }
            });
        }
        let n = idioma::IDIOMAS.iter().find(|x| x.0 == self.0).map_or("Continuar", |x| x.2);
        let mut ya = ui.input(|i| i.key_pressed(Key::Enter));
        pie(ui, |ui| ya |= principal(ui, n));
        if ya {
            a.guarda(json!({"lang": self.0}));
            a.cierra();
            a.empezar();
        }
    }
}
pub struct Asistente {
    paso: usize,
    ld: String,
    mc: String,
}
impl Asistente {
    pub fn nuevo(a: &App) -> Self {
        Self { paso: 0, ld: a.sel.ld.clone(), mc: a.sel.mc.clone() }
    }
}
impl Modal for Asistente {
    fn titulo(&self) -> &'static str { "asistente" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        ui.horizontal(|ui| for k in 0..4 {
            let (q, _) = ui.allocate_exact_size(vec2(if k == self.paso { 26.0 } else { 10.0 }, 8.0), Sense::hover());
            ui.painter().rect_filled(q, 4.0, if k <= self.paso { tm().ac } else { tm().m.gamma_multiply(0.35) });
        });
        match self.paso {
            0 => {
                titulo(ui, "1 · Tu cuenta", "Entra con Microsoft para jugar online, o crea un nombre offline para empezar ya.");
                cuentas(a, ui);
            }
            1 => {
                let r = a.recomendada();
                titulo(ui, "2 · Memoria RAM", &format!("Tu PC tiene {} GB. Lo recomendado son {r} GB (la mitad): más no siempre va mejor.", a.total));
                ajustes::valor_ram(a, ui);
            }
            2 => {
                titulo(ui, "3 · Color y tema", "Puedes cambiarlo cuando quieras en Ajustes → Apariencia.");
                etiqueta(ui, "Color");
                ajustes::elegir_acento(a, ui);
                etiqueta(ui, "Tema");
                ajustes::elegir_tema(a, ui);
            }
            _ => {
                titulo(ui, "4 · Tu versión", "Elige con qué vas a jugar. Se instalará al pulsar «Lanzar juego».");
                etiqueta(ui, "Cargador");
                if let Some(k) = chips(ui, CARGADORES.map(|k| (k, k.to_string(), true)), &self.ld) {
                    self.ld = k;
                    if !a.cargadores.hay(&self.ld, &self.mc) {
                        if let Some(v) = a.versiones.iter().find(|v| v.1 == "release" && a.cargadores.hay(&self.ld, &v.0)) {
                            self.mc = v.0.clone();
                        }
                    }
                }
                etiqueta(ui, "Versión");
                let l = paginas::opciones_version(a, "release", &self.ld, &self.mc);
                selector(ui, "wzs", &mut self.mc, &l, 260.0);
            }
        }
        let mut fin = None;
        pie(ui, |ui| {
            if self.paso == 3 {
                if principal(ui, "Terminar y jugar") {
                    fin = Some(true);
                }
                if boton(ui, "Terminar") {
                    fin = Some(false);
                }
            } else if principal(ui, "Siguiente") {
                self.paso += 1;
                return;
            }
            if self.paso == 0 {
                if boton(ui, "Omitir") {
                    a.cierra();
                }
            } else if boton(ui, "Atrás") {
                self.paso -= 1;
            }
        });
        if let Some(jugar) = fin {
            a.elige(&self.mc, "release", Some(&self.ld), "");
            a.cierra();
            a.flash("¡Listo! Ya puedes jugar");
            if jugar {
                a.ve(Pag::Inicio);
                a.jugar();
            }
        }
    }
}
pub struct Novedades;
const HISTORIAL: [(&str, &[&str]); 3] = [
    ("1.0.1 · Todo lo de Nova Launcher 0.2.20-beta.6, en Rust", &["Pestañas nuevas: Servidores, Mundos, Logros, Perfil, Estadísticas y Skin.", "Menú de Nova dentro del juego, con sus ajustes, fondos propios y perfiles del HUD.", "Capturas y clips de los últimos 30 s, copias de seguridad de los mundos y modpacks compartidos con un enlace.", "Prueba de rendimiento, modo batería, overlay para OBS, estado en Discord y mods de CurseForge.", "El launcher se actualiza solo desde GitHub y comprueba cada descarga."]),
    ("1.0.0 · Interfaz nativa en Rust", &["La ventana ya no usa WebView2 ni JavaScript: todo el launcher es un solo programa en Rust.", "Gasta mucha menos memoria y solo se vuelve a dibujar cuando algo cambia."]),
    ("0.1.0 · Primera versión en Rust", &["Instancias, perfiles con PIN y cuentas, con los datos en su propia carpeta: no toca la del Nova Launcher original.", "Java automático y descargas que se reanudan y se comprueban.", "Vanilla, Fabric, Forge y NeoForge.", "Mods, modpacks, shaders y texturas de Modrinth.", "Consola, análisis de cierres, diagnóstico, limpieza, temas e idiomas."]),
];
impl Modal for Novedades {
    fn titulo(&self) -> &'static str { "novedades" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "rocket", tm().ac, &format!("{} {}", t("Novedades de Nova Launcher"), env!("CARGO_PKG_VERSION")), "Esto es lo que trae esta versión", true);
        for (n, l) in HISTORIAL {
            texto(ui, n, 14.0, tm().ac, true);
            for x in l {
                dato(ui, &format!("•  {}", t(x)), 13.0, tm().tx, false);
            }
            ui.add_space(6.0);
        }
        cerrar_pie(a, ui, "Entendido");
    }
}

// ---- Perfiles ----
pub struct Selector {
    pub obligado: bool,
    elegido: Option<Value>,
    pin: String,
    error: String,
    cambiando: bool,
}
impl Selector {
    pub fn nuevo(obligado: bool) -> Self {
        Self { obligado, elegido: None, pin: String::new(), error: String::new(), cambiando: false }
    }
    /// Devuelve `false` cuando ya se ha terminado.
    pub fn ui(&mut self, a: &mut App, ctx: &Context) -> bool {
        let q = ctx.content_rect();
        let mut sigue = true;
        let mut entra = None;
        let r = egui::Area::new(egui::Id::unique("selector")).order(egui::Order::Foreground).fixed_pos(pos2(0.0, 41.0)).show(ctx, |ui| {
            let q = Rect::from_min_max(pos2(0.0, 41.0), q.max);
            ui.allocate_rect(q, Sense::click());
            ui.painter().rect_filled(q, 0.0, tm().bg.gamma_multiply(0.94));
            ui.scope_builder(egui::UiBuilder::new().max_rect(q).layout(Layout::top_down(Align::Center)), |ui| {
                ui.add_space((q.height() * 0.5 - 190.0).max(16.0));
                let (l, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                icono::logo(ui.painter(), l.center(), 62.0, tm().ac);
                texto(ui, "¿Quién juega?", 24.0, tm().tx, true);
                ui.add_space(12.0);
                if self.cambiando {
                    cargando(ui, "Cambiando de perfil…");
                    return;
                }
                let l = lista(&a.perfiles["list"]).to_vec();
                let por_fila = ((q.width() - 60.0) / 132.0).floor().max(1.0) as usize;
                for f in l.chunks(por_fila) {
                    ui.allocate_ui_with_layout(vec2(f.len() as f32 * 132.0 - 12.0, 128.0), Layout::left_to_right(Align::Center), |ui| for p in f {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let (q, r) = ui.allocate_exact_size(vec2(120.0, 124.0), Sense::click());
                        let on = p["id"] == a.perfiles["me"] || self.elegido.as_ref().is_some_and(|e| e["id"] == p["id"]);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s(p, "name")));
                        ui.painter().rect(q, redondeo(18.0), tm().p2, Stroke::new(1.0, if on || r.hovered() || r.has_focus() { tm().ac } else { tm().l }), StrokeKind::Inside);
                        inicial(ui.painter(), Rect::from_center_size(q.center() - vec2(0.0, 14.0), vec2(60.0, 60.0)), s(p, "name"), color(s(p, "color")).unwrap_or(tm().ac));
                        let mut j = rico(s(p, "name"), 13.0, tm().tx, true);
                        j.wrap = egui::text::TextWrapping::truncate_at_width(108.0);
                        let g = ui.painter().layout_job(j);
                        ui.painter().galley(pos2(q.center().x - g.size().x / 2.0, q.bottom() - 30.0), g, tm().tx);
                        if p["pin"] == true {
                            icono::pintar(ui.painter(), q.right_top() + vec2(-16.0, 16.0), 13.0, "lock", tm().m);
                        }
                        if r.clicked() {
                            self.pin.clear();
                            self.error.clear();
                            if p["pin"] == true { self.elegido = Some(p.clone()) } else { entra = Some((p.clone(), String::new())) }
                        }
                    });
                }
                if let Some(p) = &self.elegido {
                    texto(ui, &format!("PIN de {}", s(p, "name")), 13.0, tm().tx, true);
                    let r = campo_de(ui, "pfpi", &mut self.pin, "••••", 120.0, 4, true);
                    self.pin.retain(|c| c.is_ascii_digit());
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    if self.pin.len() == 4 {
                        entra = Some((p.clone(), std::mem::take(&mut self.pin)));
                    }
                }
                if !self.error.is_empty() {
                    texto(ui, &self.error, 12.0, ROJO, false);
                }
                if !self.obligado {
                    ui.add_space(12.0);
                    ui.allocate_ui_with_layout(vec2(250.0, 34.0), Layout::left_to_right(Align::Center), |ui| {
                        if mini(ui, "Gestionar perfiles", Tipo::Normal) {
                            sigue = false;
                            a.gestionar_perfiles();
                        }
                        if mini(ui, "Cerrar", Tipo::Normal) {
                            sigue = false;
                        }
                    });
                }
            });
        });
        ctx.move_to_top(r.response.layer_id);
        if let Some((p, pin)) = entra {
            match a.ya("perfiles:select", json!({"id": p["id"], "pin": pin})) {
                Ok(r) if r["same"] == true => {
                    sigue = false;
                    a.ver_perfiles();
                    if self.obligado {
                        // lo que se pidió con el perfil cerrado se le negó
                        a.cargar();
                        return false;
                    }
                }
                Ok(_) => self.cambiando = true,
                Err(e) => self.error = e.msg,
            }
        }
        if !sigue {
            a.quita_selector();
        }
        sigue
    }
}
#[derive(Default)]
pub struct Perfiles {
    nombres: std::collections::HashMap<String, String>,
    nuevo: String,
    error: String,
}
impl Perfiles {
    fn pon(&mut self, a: &mut App, r: Result<Value>) {
        match r {
            Ok(v) => {
                a.perfiles = v;
                self.error.clear();
                self.nombres.clear();
            }
            Err(e) => self.error = e.msg,
        }
    }
}
impl Modal for Perfiles {
    fn titulo(&self) -> &'static str { "perfiles" }
    fn ancho(&self) -> f32 { 640.0 }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "users", tm().ac, "Perfiles", "Una persona por perfil en este PC: cada uno con sus cuentas y ajustes", true);
        suave(ui, "Cada perfil tiene sus cuentas, tema y ajustes. Las instancias y las versiones descargadas se comparten para no ocupar disco dos veces.");
        let p = a.perfiles.clone();
        for x in lista(&p["list"]) {
            let id = s(x, "id").to_string();
            ui.push_id(&id, |ui| fila(ui, tm().l, |ui| {
                ui.horizontal(|ui| {
                    let (q, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                    inicial(ui.painter(), q, s(x, "name"), color(s(x, "color")).unwrap_or(tm().ac));
                    let n = self.nombres.entry(id.clone()).or_insert_with(|| s(x, "name").into());
                    let r = campo_de(ui, "n", n, "Nombre", 210.0, 20, false);
                    let n = n.clone();
                    if r.lost_focus() && n != s(x, "name") {
                        let r = a.ya("perfiles:edit", json!({"id": id, "name": n}));
                        self.pon(a, r);
                    }
                    let tiene = x["pin"] == true;
                    if mini(ui, if tiene { "Cambiar PIN" } else { "Poner PIN" }, Tipo::Normal) {
                        let id = id.clone();
                        let nuevo = move |a: &mut App, viejo: String| a.pide_pin("PIN nuevo de 4 cifras (vacío = sin PIN)", move |a, pin| {
                            if !pin.is_empty() && pin.len() != 4 {
                                return a.flash("El PIN son 4 cifras");
                            }
                            match a.ya("perfiles:pin", json!({"id": id, "old": viejo, "pin": pin})) { Ok(v) => a.perfiles = v, Err(e) => a.flash(e.msg) }
                        });
                        if tiene { a.pide_pin("PIN actual", nuevo) } else { nuevo(a, String::new()) }
                    }
                    if x["id"] == p["me"] {
                        insignia(ui, "En uso", tm().ac);
                    } else if boton_icono(ui, "trash", 28.0, tm().m, "Borrar perfil").clicked() {
                        let (id, n) = (id.clone(), s(x, "name").to_string());
                        a.pregunta(format!("¿Borrar el perfil «{n}»? Se pierden sus cuentas y ajustes (las instancias se quedan)."), move |a| {
                            let borra = move |a: &mut App, pin: String| match a.ya("perfiles:del", json!({"id": id, "pin": pin})) { Ok(v) => a.perfiles = v, Err(e) => a.flash(e.msg) };
                            if tiene { a.pide_pin(format!("PIN de {n}"), borra) } else { borra(a, String::new()) }
                        });
                    }
                });
                if let Some(c) = muestras(ui, COLORES_PERFIL.map(|c| (c, "", color(c).unwrap_or(tm().ac))), s(x, "color")) {
                    let r = a.ya("perfiles:edit", json!({"id": id, "color": c}));
                    self.pon(a, r);
                }
            }));
        }
        ui.horizontal(|ui| {
            campo_de(ui, "nuevo", &mut self.nuevo, "Nombre del perfil nuevo", 260.0, 20, false);
            if boton(ui, "Crear perfil") {
                let r = a.ya("perfiles:add", json!({"name": self.nuevo.trim()}));
                if r.is_ok() {
                    self.nuevo.clear();
                }
                self.pon(a, r);
            }
        });
        if !self.error.is_empty() {
            texto(ui, &self.error, 12.0, ROJO, false);
        }
        let mut otros = p["hideOthers"] == true;
        let mut ocultas: Vec<Value> = lista(&p["hiddenInst"]).to_vec();
        let mut cambia = casilla(ui, &mut otros, "Ocultar las instancias de los demás perfiles");
        if !lista(&p["insts"]).is_empty() {
            etiqueta(ui, "Ocultar en este perfil");
        }
        for i in lista(&p["insts"]) {
            let mut on = ocultas.contains(&i["id"]);
            if casilla_dato(ui, &mut on, s(i, "name")) {
                cambia = true;
                if on { ocultas.push(i["id"].clone()) } else { ocultas.retain(|x| *x != i["id"]) }
            }
        }
        if cambia {
            let r = a.ya("perfiles:hide", json!({"hideOthers": otros, "hiddenInst": ocultas}));
            self.pon(a, r);
            a.leer_instancias();
        }
        suave(ui, "El PIN impide abrir el perfil desde el launcher, pero no cifra los archivos del disco.");
    }
}

// ---- Instancias ----
pub struct Crear {
    nombre: String,
    tocado: bool,
    ld: String,
    tipo: String,
    mc: String,
    controles: bool,
}
impl Crear {
    pub fn nueva(a: &App) -> Self {
        Self { nombre: String::new(), tocado: false, ld: a.sel.ld.clone(), tipo: a.sel.tipo.clone(), mc: a.sel.mc.clone(), controles: true }
    }
}
impl Modal for Crear {
    fn titulo(&self) -> &'static str { "crear" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "box", tm().ac, "Crear instancia", "Con sus propios mundos, mods y ajustes. No abre el juego.", true);
        if !self.tocado {
            self.nombre = format!("{} {}", self.ld, self.mc);
        }
        campo_con(ui, "Nombre", |ui| {
            let w = ui.available_width();
            self.tocado |= campo_de(ui, "cnm", &mut self.nombre, "", w, 40, false).changed();
        });
        etiqueta(ui, "Cargador");
        if let Some(k) = chips(ui, CARGADORES.map(|k| (k, k.to_string(), a.cargadores.hay(k, &self.mc))), &self.ld) {
            self.ld = k;
        }
        etiqueta(ui, "Tipo de versión");
        if let Some(k) = chips(ui, TIPOS[1..].iter().map(|x| (x.0, x.1.to_string(), true)), &self.tipo) {
            self.tipo = k;
        }
        campo_con(ui, "Versión de Minecraft", |ui| {
            let l = paginas::opciones_version(a, &self.tipo, &self.ld, &self.mc);
            if selector(ui, "cmc", &mut self.mc, &l, 240.0) && !a.cargadores.hay(&self.ld, &self.mc) {
                self.ld = "Vanilla".into();
            }
        });
        casilla(ui, &mut self.controles, "Usar mis controles");
        suave(ui, "Copia las teclas, sensibilidad, FOV, sonido, idioma y escala de la última instancia que jugaste. No toca los ajustes de vídeo ni los de otros mods.");
        pie(ui, |ui| {
            if principal(ui, "Crear instancia") {
                let n = self.nombre.trim().to_string();
                if n.is_empty() {
                    return a.flash("Escribe un nombre");
                }
                let tipo = a.versiones.iter().find(|v| v.0 == self.mc).map_or(self.tipo.clone(), |v| v.1.clone());
                match a.ya("inst:save", json!({"name": n, "mc": self.mc, "ld": self.ld, "type": tipo, "manual": true, "copyControls": self.controles})) {
                    Ok(_) => {
                        a.leer_instancias();
                        a.cierra();
                        a.flash(format!("Instancia «{n}» creada ✓"));
                    }
                    Err(e) => a.flash(e.msg),
                }
            }
            if boton(ui, "Cancelar") {
                a.cierra();
            }
        });
    }
}

/// Detalles de una instancia y sus mods.
pub struct Gestor {
    id: String,
    nombre: String,
    nota: String,
    q: String,
    l: Vec<Value>,
    info: Value,
    pide: Option<Espera<Result<Value>>>,
    mira: Option<Espera<Result<Value>>>,
    anade: Option<Espera<Result<Value>>>,
    actualiza: Option<(Espera<(usize, usize)>, String)>,
    sin_red: bool,
    primera: bool,
}
impl Gestor {
    pub fn nuevo(a: &App, id: &str) -> Option<Self> {
        let i = a.instancia(id)?;
        let mut g = Self { id: id.into(), nombre: s(i, "name").into(), nota: s(i, "note").into(), q: String::new(), l: vec![], info: Value::Null, pide: None, mira: None, anade: None, actualiza: None, sin_red: false, primera: true };
        g.releer(a);
        Some(g)
    }
    fn releer(&mut self, a: &App) {
        let id = self.id.clone();
        self.pide = Some(a.espera(move |c| ipc::atender(c, "mods:list", &json!(id))));
    }
    fn actualizar(&mut self, a: &App, l: Vec<Value>, que: String) {
        let id = self.id.clone();
        self.actualiza = Some((a.espera(move |c| {
            let n = l.len();
            let mal = l.iter().filter(|m| {
                let u = &m["u"];
                ipc::atender(c, "mods:update", &json!({"id": id, "file": m["file"], "url": u["url"], "filename": u["filename"], "sha1": u["sha1"], "sha512": u["sha512"]})).is_err()
            }).count();
            (n - mal, mal)
        }), que));
    }
    fn recoge(&mut self, a: &mut App) {
        if let Some(r) = self.pide.as_mut().and_then(|e| e.tomar()) {
            self.pide = None;
            match r {
                Ok(v) => self.l = lista(&v).to_vec(),
                Err(e) => a.flash(e.msg),
            }
            let nuevos = self.l.iter().any(|m| self.info[s(m, "sha1")].is_null());
            if std::mem::take(&mut self.primera) || nuevos {
                let (id, h) = (self.id.clone(), self.l.iter().map(|m| m["sha1"].clone()).collect::<Vec<_>>());
                self.mira = (!h.is_empty()).then(|| a.espera(move |c| ipc::atender(c, "mods:check", &json!({"id": id, "hashes": h}))));
            }
        }
        if let Some(r) = self.mira.as_mut().and_then(|e| e.tomar()) {
            self.mira = None;
            self.sin_red = r.is_err();
            self.info = r.unwrap_or_default();
        }
        if let Some(r) = self.anade.as_mut().and_then(|e| e.tomar()) {
            self.anade = None;
            match r { Ok(v) if v != false && v != 0 => self.releer(a), Err(e) => a.flash(e.msg), _ => {} }
        }
        if let Some((bien, mal)) = self.actualiza.as_mut().and_then(|e| e.0.tomar()) {
            self.actualiza = None;
            a.flash(if mal > 0 { format!("{bien} mods actualizados, {mal} con error") } else { format!("{bien} mods actualizados") });
            self.primera = true;
            self.releer(a);
        }
    }
}
impl Modal for Gestor {
    fn titulo(&self) -> &'static str { "gestor" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        self.recoge(a);
        let Some(i) = a.instancia(&self.id).cloned() else { return a.cierra() };
        let id = json!(self.id);
        cab_inst(a, ui, &i, s(&i, "name"), &format!("{} · Minecraft {} · {}", s(&i, "ld"), s(&i, "mc"), linea_juego(&i)));
        campo_con(ui, "Nombre", |ui| { let w = ui.available_width(); campo_de(ui, "dn", &mut self.nombre, "", w, 40, false); });
        campo_con(ui, "Descripción", |ui| { parrafo(ui, "dd", &mut self.nota, "Para qué usas esta instancia, mods que faltan…"); });
        ui.horizontal_wrapped(|ui| {
            let cambia = self.nombre.trim() != s(&i, "name") || self.nota.trim() != s(&i, "note");
            if si(ui, cambia && !self.nombre.trim().is_empty(), |ui| mini(ui, "Guardar cambios", Tipo::Principal)) {
                match a.ya("inst:update", json!({"id": id, "patch": {"name": self.nombre.trim(), "note": self.nota.trim()}})) {
                    Ok(_) => a.flash("Instancia guardada ✓"),
                    Err(e) => a.flash(e.msg),
                }
                a.leer_instancias();
            }
            if si(ui, !a.jugando, |ui| mini(ui, "Jugar", Tipo::Principal)) {
                a.cierra();
                a.elige_inst(&i);
                a.ve(Pag::Inicio);
                a.lanzar(&self.id, "");
            }
            if mini(ui, "Opciones", Tipo::Normal) {
                a.opciones_de(&self.id);
            }
            if mini(ui, "Abrir carpeta", Tipo::Normal) {
                a.orden("inst:open", json!({"id": id, "sub": ""}));
            }
        });
        ui.separator();
        let con: Vec<Value> = self.l.iter().filter(|m| self.info[s(m, "sha1")]["update"].is_object()).map(|m| json!({"file": m["file"], "u": self.info[s(m, "sha1")]["update"]})).collect();
        let n = self.l.len();
        let est = if self.pide.is_some() && n == 0 { t("Cargando…") } else if n == 0 { "0 mods".into() } else {
            format!("{n} mods · {}", if self.mira.is_some() { t("comprobando actualizaciones…") } else if self.sin_red { t("sin conexión con Modrinth") } else if con.is_empty() { t("todo al día") } else { format!("{} {}", con.len(), t("con actualización")) })
        };
        ui.horizontal(|ui| {
            dato(ui, "Mods", 15.0, tm().tx, true);
            dato(ui, &est, 12.0, tm().m, false);
        });
        ui.horizontal_wrapped(|ui| {
            campo(ui, "mq", &mut self.q, "Filtrar mods…", 180.0);
            if !con.is_empty() && si(ui, self.actualiza.is_none(), |ui| mini(ui, if self.actualiza.is_some() { "Actualizando…" } else { "Actualizar todo" }, Tipo::Principal)) {
                self.actualizar(a, con.clone(), String::new());
            }
            if mini(ui, "Añadir mods, shaders y texturas", Tipo::Principal) {
                let m = Anadir::nuevo(a, i.clone());
                a.abre(m);
            }
            if si(ui, self.anade.is_none(), |ui| mini(ui, "Añadir .jar", Tipo::Normal)) {
                let id = id.clone();
                self.anade = Some(a.espera(move |c| ipc::atender(c, "mods:add", &id)));
            }
            if mini(ui, "Abrir carpeta de mods", Tipo::Normal) {
                a.orden("inst:open", json!({"id": id, "sub": "mods"}));
            }
        });
        let q = self.q.trim().to_lowercase();
        let l: Vec<Value> = self.l.iter().filter(|m| q.is_empty() || s(m, "file").to_lowercase().contains(&q) || s(&self.info[s(m, "sha1")], "title").to_lowercase().contains(&q)).cloned().collect();
        if l.is_empty() {
            suave(ui, if self.pide.is_some() { "Cargando…" } else if n > 0 { "Ningún mod coincide con el filtro." } else { "Esta instancia aún no tiene mods. Instálalos desde la pestaña Mods o añade un .jar." });
        }
        let mut que = None;
        virtuales(ui, l.len(), 54.0, 6.0, |ui, k| {
            let m = &l[k];
            let i = &self.info[s(m, "sha1")];
            let f = s(m, "file").trim_end_matches(".disabled");
            let tit = if s(i, "title").is_empty() { f.trim_end_matches(".jar") } else { s(i, "title") };
            let sub = format!("{f} · {}{}{}", tamano(m["size"].as_u64().unwrap_or(0)), if s(i, "ver").is_empty() { String::new() } else { format!(" · v{}", s(i, "ver")) }, if s(i, "title").is_empty() { format!(" · {}", t("archivo local")) } else { String::new() });
            let on = m["enabled"] == true;
            Fila { alto: 54.0, apagada: !on, lado: 36.0, lineas: &[(tit, 13.0, true), (&sub, 11.5, false)], ..Default::default() }.ver(ui, |ui, q| if !a.img.pintar(ui.painter(), q, s(i, "icon"), 8.0, Color32::WHITE) { cuadro_en(ui, q, "puzzle", tm().m) }, |ui| {
                if mini(ui, "Borrar", Tipo::Peligro) {
                    que = Some(("rm", m.clone()));
                }
                let mut v = on;
                if interruptor(ui, &mut v, if on { "Desactivar" } else { "Activar" }) {
                    que = Some(("tg", m.clone()));
                }
                if i["update"].is_object() {
                    let mia = self.actualiza.as_ref().is_some_and(|x| x.1 == s(m, "file"));
                    let n = if mia { "Actualizando…".into() } else { format!("{} {}", t("Actualizar a"), s(&i["update"], "ver")) };
                    if si(ui, self.actualiza.is_none(), |ui| mini(ui, &n, Tipo::Principal)) {
                        que = Some(("up", json!({"file": m["file"], "u": i["update"]})));
                    }
                }
            });
        });
        match que {
            Some(("tg", m)) => {
                if let Err(e) = a.ya("mods:toggle", json!({"id": id, "file": m["file"]})) {
                    a.flash(e.msg);
                }
                self.releer(a);
            }
            Some(("up", m)) => {
                let f = s(&m, "file").to_string();
                self.actualizar(a, vec![m], f);
            }
            Some((_, m)) => {
                let id = self.id.clone();
                a.pregunta("¿Borrar este mod de la instancia?", move |a| {
                    if let Err(e) = a.ya("mods:remove", json!({"id": id, "file": m["file"]})) {
                        a.flash(e.msg);
                    }
                    // la ventana se vuelve a abrir con la lista nueva
                    a.mods_de(&id);
                });
            }
            None => {}
        }
    }
}

pub struct Opciones {
    i: Value,
    e: Value,
    tags: String,
    rec: Espera<Result<Value>>,
    vers: Option<Espera<Result<Value>>>,
    haciendo: Option<&'static str>,
    hecho: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Opciones {
    pub fn nueva(a: &App, id: &str) -> Option<Self> {
        let i = a.instancia(id)?.clone();
        let tags = lista(&i["tags"]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        let d = json!(id);
        let mut o = Self { e: i.clone(), tags, rec: a.espera(move |c| ipc::atender(c, "ram:rec", &d)), vers: None, haciendo: None, hecho: Default::default(), i };
        o.versiones(a);
        Some(o)
    }
    fn versiones(&mut self, a: &App) {
        if s(&self.i, "ld") != "Vanilla" {
            let d = json!({"ld": self.i["ld"], "mc": self.i["mc"]});
            self.vers = Some(a.espera(move |c| ipc::atender(c, "loader:versions", &d)));
        }
    }
    fn texto(&mut self, ui: &mut Ui, k: &str, max: usize, pista: &str) {
        let mut v = s(&self.e, k).to_string();
        let w = ui.available_width();
        if campo_de(ui, k, &mut v, pista, w, max, false).changed() {
            self.e[k] = json!(v);
        }
    }
    fn lista(&mut self, ui: &mut Ui, k: &str, l: &[(&str, &str)]) {
        let mut v = s(&self.e, k).to_string();
        if selector(ui, k, &mut v, &l.iter().map(|x| (x.0.into(), x.1.into())).collect::<Vec<_>>(), 240.0) {
            self.e[k] = json!(v);
        }
    }
}
impl Modal for Opciones {
    fn titulo(&self) -> &'static str { "opciones" }
    fn ancho(&self) -> f32 { 640.0 }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        let i = self.i.clone();
        let id = s(&i, "id").to_string();
        if self.hecho.swap(false, std::sync::atomic::Ordering::SeqCst) {
            self.haciendo = None;
        }
        cab_inst(a, ui, &i, "Opciones de la instancia", &format!("{} · {}", s(&i, "ld"), s(&i, "mc")));
        campo_con(ui, "Nombre", |ui| self.texto(ui, "name", 40, ""));
        campo_con(ui, "Icono", |ui| {
            ui.horizontal_wrapped(|ui| for n in ICONOS {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                let on = s(&self.e, "icon") == n || n == "box" && s(&self.e, "icon").is_empty();
                let (q, r) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, n));
                ui.painter().rect(q, redondeo(9.0), tm().p2, Stroke::new(1.0, if on || r.hovered() || r.has_focus() { tm().ac } else { tm().l }), StrokeKind::Inside);
                icono::pintar(ui.painter(), q.center(), 17.0, n, if on { tm().ac } else { tm().m });
                if r.clicked() {
                    self.e["icon"] = json!(n);
                }
            });
        });
        campo_con(ui, "Color", |ui| {
            if let Some(c) = muestras(ui, std::iter::once(("", "Color del launcher", tm().ac)).chain(COLORES.iter().map(|c| (*c, "", color(c).unwrap_or(tm().ac)))), s(&self.e, "color")) {
                self.e["color"] = json!(c);
            }
        });
        let global = a.cfg["ram"].as_u64().unwrap_or(4);
        campo_con(ui, "Memoria RAM", |ui| {
            let mut v = self.e["ram"].as_f64().unwrap_or(0.0);
            ui.horizontal(|ui| {
                if deslizador(ui, &mut v, 0.0, (a.total as f64).clamp(2.0, 32.0), 1.0, 230.0, "Memoria RAM").0 {
                    self.e["ram"] = json!(v as u64);
                }
                dato(ui, &if v > 0.0 { format!("{v} GB") } else { format!("Global ({global} GB)") }, 13.0, tm().tx, true);
            });
            if let Some(Ok(r)) = self.rec.ver() {
                let (rec, n) = (r["rec"].as_f64().unwrap_or(0.0), r["mods"].as_u64().unwrap_or(0));
                let v = if v > 0.0 { v } else { global as f64 };
                ui.horizontal_wrapped(|ui| {
                    dato(ui, &format!("{}: {rec} GB · {n} mods", t("RAM recomendada")), 12.0, tm().m, false);
                    if v != rec && rec > 0.0 && mini(ui, "Usar la recomendada", Tipo::Normal) {
                        self.e["ram"] = json!(rec as u64);
                    }
                });
                if rec > 0.0 && v >= rec + 3.0 && v >= rec * 1.6 {
                    texto(ui, "Tienes mucha más de la necesaria: puede dar tirones por el recolector de memoria", 12.0, AMARILLO, false);
                } else if v <= rec - 2.0 {
                    texto(ui, "Tienes menos de la recomendada: puede ir justo", 12.0, AMARILLO, false);
                }
            }
        });
        campo_con(ui, "Java", |ui| self.texto(ui, "javaPath", 400, "Vacío = el de Ajustes (o Java automático)"));
        campo_con(ui, "Etiquetas", |ui| { let w = ui.available_width(); campo_de(ui, "tags", &mut self.tags, "Survival, Pruebas… (separadas por comas)", w, 120, false); });
        campo_con(ui, "Nota", |ui| {
            let mut v = s(&self.e, "note").to_string();
            if parrafo(ui, "note", &mut v, "Para qué usas esta instancia, mods que faltan…").changed() {
                self.e["note"] = json!(v);
            }
        });
        campo_con(ui, "Ajustes de Java", |ui| self.lista(ui, "jvmPreset", &[("", "Normales"), ("rendimiento", "Rendimiento"), ("tirones", "Pocos tirones")]));
        campo_con(ui, "Tarjeta gráfica", |ui| {
            self.lista(ui, "gpu", &[("", "Automática"), ("high", "Usar la más potente")]);
            suave(ui, "En portátiles con dos tarjetas gráficas obliga a Java a usar la dedicada (Windows 10/11).");
        });
        campo_con(ui, "Menú de Nova", |ui| {
            let mut v = if self.e["noNova"] == true { "1" } else { "" }.to_string();
            if selector(ui, "noNova", &mut v, &[(String::new(), "Activado".into()), ("1".into(), "Jugar sin el menú de Nova".into())], 240.0) {
                self.e["noNova"] = json!(v == "1");
            }
            suave(ui, "Salida rápida si el menú da problemas con un mod o servidor. También puedes mantener Mayús al pulsar Jugar.");
        });
        campo_con(ui, "Copias automáticas", |ui| {
            self.lista(ui, "bkFreq", &[("", "Nunca"), ("daily", "Diaria"), ("3d", "Cada 3 días"), ("weekly", "Semanal")]);
            if !s(&self.e, "bkFreq").is_empty() {
                let mut v = self.e["bkMax"].as_f64().unwrap_or(5.0);
                ui.horizontal(|ui| {
                    if deslizador(ui, &mut v, 1.0, 50.0, 1.0, 180.0, "Máximo de copias automáticas").0 {
                        self.e["bkMax"] = json!(v as u64);
                    }
                    dato(ui, &format!("{}: {v}", t("Máximo de copias automáticas")), 12.0, tm().m, false);
                });
            }
            suave(ui, "Se hacen al abrir el launcher y al cerrar el juego, nunca con la instancia abierta. Al pasar el máximo se borran las automáticas más antiguas; las manuales no se tocan.");
        });
        if s(&i, "ld") != "Vanilla" {
            campo_con(ui, &format!("Versión de {}", s(&i, "ld")), |ui| {
                let mut l = vec![(String::new(), "Automática (recomendada)".to_string())];
                let (mut fallo, mut fuera) = (None, false);
                match self.vers.as_mut().and_then(|e| e.ver()) {
                    None => return cargando(ui, "Cargando…"),
                    Some(Err(e)) => fallo = Some(e.msg.clone()),
                    Some(Ok(v)) => {
                        fuera = !lista(v).is_empty() && lista(v).iter().all(|x| x["off"] == true);
                        l.extend(lista(v).iter().map(|x| (s(x, "v").to_string(), format!("{}{}", s(x, "v"), if x["stable"] == true { "" } else { " (beta)" }))));
                    }
                }
                let mut v = s(&self.e, "loaderVersion").to_string();
                if !l.iter().any(|x| x.0 == v) {
                    l.insert(1, (v.clone(), v.clone()));
                }
                if selector(ui, "olv", &mut v, &l, 240.0) {
                    self.e["loaderVersion"] = json!(v);
                }
                if fuera {
                    suave(ui, "Sin conexión con Fabric: se muestra la lista incluida en el launcher (puede faltar alguna versión muy nueva). Si falla al jugar con la versión elegida, prueba con otra red o con «Automática».");
                }
                if let Some(e) = fallo {
                    texto(ui, &e, 12.0, ROJO, false);
                    if mini(ui, "Reintentar", Tipo::Normal) {
                        self.versiones(a);
                    }
                }
            });
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if mini(ui, "Abrir carpeta", Tipo::Normal) {
                a.orden("inst:open", json!({"id": id, "sub": ""}));
            }
            if mini(ui, "Duplicar", Tipo::Normal) {
                a.abre(Duplicar { i: i.clone(), ya: false });
            }
            if mini(ui, "Compartir modpack", Tipo::Normal) {
                let m = crate::mas_ventanas::Compartir::nuevo(a, &id);
                a.abre(m);
            }
            if mini(ui, "Mundos", Tipo::Normal) {
                a.cierra();
                a.ve(Pag::Mundos);
                a.p.mas.mundo_de = id.clone();
            }
            if mini(ui, "Capturas", Tipo::Normal) {
                let m = crate::mas_ventanas::Capturas::nueva(a, &id);
                a.abre(m);
            }
            if mini(ui, "Copias de seguridad", Tipo::Normal) {
                let m = crate::mas_ventanas::Copias::nueva(a, &id);
                a.abre(m);
            }
            if mini(ui, "Exportar…", Tipo::Normal) {
                a.abre(Exportar { i: i.clone(), clase: "mrpack".into(), mundos: false, r: None });
            }
            let ay = t("Instala los mods de rendimiento de tu cargador y baja ajustes de vídeo pesados (guarda una copia de options.txt)");
            if si(ui, self.haciendo.is_none(), |ui| mini_r(ui, self.haciendo.unwrap_or("Optimizar FPS"), Tipo::Normal).on_hover_text(ay).clicked()) {
                let q = if s(&i, "ld") == "Vanilla" { "Se bajarán algunos ajustes de vídeo pesados (se guarda una copia de options.txt). Con Fabric ganarías bastante más: se pueden instalar mods de rendimiento. ¿Seguir?" } else { "Se instalarán mods de rendimiento y se bajarán algunos ajustes de vídeo pesados (se guarda una copia de options.txt). ¿Seguir?" };
                let (id, h) = (id.clone(), self.hecho.clone());
                a.pregunta(q, move |a| {
                    a.flash("Optimizando…");
                    a.pide("inst:optimize", json!(id), move |a, r| {
                        h.store(true, std::sync::atomic::Ordering::SeqCst);
                        a.flash(match r { Ok(r) => resumen_fps(&r), Err(e) => e.msg });
                    });
                });
            }
            if mini(ui, "Borrar instancia", Tipo::Peligro) {
                paginas::borrar(a, &i);
            }
        });
        pie(ui, |ui| {
            if principal(ui, "Guardar") {
                let mut p = json!({"tags": self.tags});
                for k in ["name", "icon", "color", "ram", "javaPath", "jvmPreset", "gpu", "note", "loaderVersion", "noNova", "bkFreq", "bkMax"] {
                    if !self.e[k].is_null() && !(k == "name" && s(&self.e, k).trim().is_empty()) {
                        p[k] = self.e[k].clone();
                    }
                }
                match a.ya("inst:update", json!({"id": id, "patch": p})) {
                    Ok(_) => {
                        a.leer_instancias();
                        a.cierra();
                        a.flash("Cambios guardados");
                    }
                    Err(e) => a.flash(e.msg),
                }
            }
            if boton(ui, "Cancelar") {
                a.cierra();
            }
        });
    }
}
fn resumen_fps(r: &Value) -> String {
    let n = |k: &str| r[k].as_array().map_or(0, Vec::len);
    let mut p = vec![];
    for (k, x) in [("installed", "mods instalados"), ("changes", "ajustes bajados"), ("failed", "sin versión para esta instancia")] {
        if n(k) > 0 {
            p.push(format!("{} {}", n(k), t(x)));
        }
    }
    if r["noOptions"] == true {
        p.push(t("juega una vez para que se pueda ajustar options.txt"));
    }
    if p.is_empty() { "Ya estaba optimizada".into() } else { format!("FPS: {}", p.join(" · ")) }
}
struct Duplicar {
    i: Value,
    ya: bool,
}
impl Modal for Duplicar {
    fn titulo(&self) -> &'static str { "duplicar" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab_inst(a, ui, &self.i.clone(), "Duplicar instancia", "¿Copiar también los mundos?");
        suave(ui, "Sin mundos se copia todo lo demás (mods, ajustes, packs) y la copia empieza sin partidas guardadas.");
        if self.ya {
            return cargando(ui, "Duplicando…");
        }
        let mut con = None;
        pie(ui, |ui| {
            if principal(ui, "Con mundos") {
                con = Some(true);
            }
            if boton(ui, "Sin mundos") {
                con = Some(false);
            }
            if boton(ui, "Cancelar") {
                a.opciones_de(s(&self.i, "id"));
            }
        });
        if let Some(m) = con {
            self.ya = true;
            a.pide("inst:dup", json!({"id": self.i["id"], "worlds": m}), |a, r| {
                a.leer_instancias();
                a.cierra();
                a.flash(match r { Ok(_) => "Instancia duplicada".into(), Err(e) => e.msg });
            });
        }
    }
}
struct Exportar {
    i: Value,
    clase: String,
    mundos: bool,
    r: Option<Espera<Result<Value>>>,
}
impl Modal for Exportar {
    fn titulo(&self) -> &'static str { "exportar" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab_inst(a, ui, &self.i.clone(), &format!("Exportar «{}»", s(&self.i, "name")), "Para pasarla a otro PC o a otra persona");
        if let Some(k) = chips(ui, [("mrpack", "Modrinth (.mrpack)".to_string(), true), ("zip", "ZIP (.zip)".to_string(), true)], &self.clase) {
            self.clase = k;
        }
        suave(ui, if self.clase == "mrpack" { "Modpack de Modrinth (.mrpack): pesa poco; los mods se vuelven a descargar al importar. Los que no estén en Modrinth se incluyen dentro del archivo. Sirve también en otros launchers." } else { "ZIP de Nova Launcher (.zip): lleva todo dentro, mods incluidos, y pesa más. Solo se puede importar en Nova Launcher." });
        casilla(ui, &mut self.mundos, "Incluir los mundos");
        if let Some(r) = self.r.as_mut().and_then(|e| e.tomar()) {
            self.r = None;
            match r {
                Ok(r) if r["canceled"] != true => {
                    a.cierra();
                    a.flash(match r["linked"].as_u64() { Some(l) => format!("{} · {l} mods, {} .jar", t("Exportada ✓"), r["own"]), None => t("Exportada ✓") });
                }
                Err(e) => a.flash(format!("{} {}", t("No se pudo exportar:"), t(&e.msg))),
                _ => {}
            }
        }
        pie(ui, |ui| {
            if si(ui, self.r.is_none(), |ui| principal(ui, if self.r.is_some() { "Exportando…" } else { "Exportar" })) {
                let d = json!({"id": self.i["id"], "kind": self.clase, "worlds": self.mundos});
                self.r = Some(a.espera(move |c| ipc::atender(c, "inst:export", &d)));
            }
            if boton(ui, "Volver") {
                a.opciones_de(s(&self.i, "id"));
            }
        });
    }
}
pub struct Importar {
    l: Espera<Result<Value>>,
    estado: std::collections::HashMap<usize, Option<Espera<Result<Value>>>>,
}
impl Importar {
    pub fn nuevo(a: &App) -> Self {
        Self { l: a.espera(|c| ipc::atender(c, "import:scan", &Value::Null)), estado: Default::default() }
    }
}
impl Modal for Importar {
    fn titulo(&self) -> &'static str { "importar" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "folder", tm().ac, "Importar desde otro launcher", "Minecraft oficial, CurseForge, Prism y MultiMC", true);
        suave(ui, "Se copian mundos, mods, configuración, texturas, shaders y capturas a una instancia nueva. Lo original no se toca.");
        let mut fuera = vec![];
        for (k, e) in &mut self.estado {
            if let Some(r) = e.as_mut().and_then(|e| e.tomar()) {
                match r {
                    Ok(r) => {
                        *e = None;
                        a.leer_instancias();
                        a.flash(format!("{} {}", t("Instancia importada:"), s(&r["ins"], "name")));
                    }
                    Err(x) => {
                        fuera.push(*k);
                        a.flash(x.msg);
                    }
                }
            }
        }
        for k in fuera {
            self.estado.remove(&k);
        }
        let l = match self.l.ver() {
            None => return cargando(ui, "Buscando instancias…"),
            Some(Err(e)) => return drop(texto(ui, &e.msg, 13.0, ROJO, false)),
            Some(Ok(v)) => lista(v).to_vec(),
        };
        if l.is_empty() {
            suave(ui, "No se encontró nada en las carpetas habituales de otros launchers.");
        }
        for (k, x) in l.iter().enumerate() {
            let no = s(x, "unsupported");
            let d = format!("{} · {} {} · {} {} · {} mods{}", s(x, "label"), s(x, "ld"), x["mc"].as_str().unwrap_or("?"), x["worlds"], t("mundos"), x["mods"], if no.is_empty() { String::new() } else { format!(" · {}", t(no)) });
            let est = self.estado.get(&k).map(|e| e.is_some());
            let n = match est { None => "Importar", Some(true) => "Importando…", _ => "Importada ✓" };
            let mut ya = false;
            Fila { alto: 54.0, lado: 34.0, lineas: &[(s(x, "name"), 13.0, true), (&d, 11.5, false)], ..Default::default() }.ver(ui, |ui, q| cuadro_en(ui, q, "folder", tm().ac), |ui| ya = si(ui, est.is_none() && no.is_empty(), |ui| mini(ui, n, Tipo::Principal)));
            if ya {
                let d = x["dir"].clone();
                self.estado.insert(k, Some(a.espera(move |c| ipc::atender(c, "import:run", &d))));
            }
        }
    }
}

// ---- Antes y después de jugar ----
pub struct Revision {
    id: String,
    /// Mundo o servidor al que se iba a entrar.
    en: Value,
    r: Value,
    ya: Option<Espera<Result<Value>>>,
}
impl Revision {
    pub fn nueva(id: String, en: Value, r: Value) -> Self {
        Self { id, en, r, ya: None }
    }
}
impl Modal for Revision {
    fn titulo(&self) -> &'static str { "revision" }
    fn ancho(&self) -> f32 { 640.0 }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        let n = a.instancia(&self.id).map_or(String::new(), |i| s(i, "name").into());
        cab(a, ui, "puzzle", AMARILLO, "Revisión de mods", &format!("Antes de jugar con «{n}»"), true);
        suave(ui, "Estos mods pueden dar problemas o impedir que el juego abra. Tú decides qué hacer.");
        let (malos, faltan) = (lista(&self.r["problems"]).to_vec(), lista(&self.r["missing"]).to_vec());
        ScrollArea::vertical().id_salt("rev").max_height(340.0).show(ui, |ui| {
            for p in &malos {
                fila(ui, AMARILLO.gamma_multiply(0.4), |ui| {
                    normal(ui, &match s(p, "t") {
                        "loader" => format!("{} no funciona con {}", s(p, "name"), s(p, "ld")),
                        "mc" => format!("{} es para la {} y tu instancia es la {}", s(p, "name"), s(p, "mc"), s(p, "now")),
                        _ => format!("{} no es compatible con {}", s(p, "name"), s(p, "other")),
                    });
                    if s(p, "t") == "loader" {
                        suave(ui, &format!("Es un mod de {}", s(p, "has")));
                    }
                    dato(ui, s(p, "file"), 11.5, tm().m, false);
                });
            }
            for m in &faltan {
                let by = lista(&m["by"]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
                let n = if s(m, "name").is_empty() { t("una dependencia") } else { s(m, "name").into() };
                fila(ui, AMARILLO.gamma_multiply(0.4), |ui| normal(ui, &format!("{by} necesita {n}, que no está instalado")));
            }
        });
        if let Some(r) = self.ya.as_mut().and_then(|e| e.tomar()) {
            self.ya = None;
            match r {
                Ok(r) => {
                    let n = lista(&r["failed"]).len();
                    if n > 0 {
                        a.flash(format!("{} {n}", t("No se pudo instalar:")));
                        // sin lo que falta volvería a salir el mismo aviso: se deja decidir otra vez
                        return;
                    }
                    a.cierra();
                    a.lanzar_en(&self.id, self.en.clone());
                }
                Err(e) => a.flash(e.msg),
            }
        }
        let libre = self.ya.is_none();
        pie(ui, |ui| {
            let juega = |a: &mut App, x: &Self| {
                a.cierra();
                a.abrir_juego(x.id.clone(), x.en.clone());
            };
            if !malos.is_empty() && si(ui, libre, |ui| principal(ui, "Desactivar los problemáticos y jugar")) {
                let f: HashSet<&str> = malos.iter().map(|p| s(p, "file")).collect();
                let n = f.iter().filter(|f| a.ya("mods:toggle", json!({"id": self.id, "file": f})).is_ok()).count();
                a.flash(format!("{} {n}", t("Mods desactivados:")));
                juega(a, self);
            }
            if !faltan.is_empty() && si(ui, libre, |ui| boton(ui, if libre { "Instalar lo que falta" } else { "Instalando…" })) {
                let d = json!({"id": self.id, "slugs": faltan.iter().map(|m| m["pid"].clone()).collect::<Vec<_>>()});
                self.ya = Some(a.espera(move |c| ipc::atender(c, "mods:bundle", &d)));
            }
            if si(ui, libre, |ui| boton(ui, "Jugar igualmente")) {
                juega(a, self);
            }
        });
    }
}
/// Minecraft se cerró con un error: causa probable y qué hacer.
pub struct Fallo(pub Value);
impl Modal for Fallo {
    fn titulo(&self) -> &'static str { "fallo" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        let c = &self.0;
        cab(a, ui, "info", ROJO, "Minecraft se cerró con un error", &format!("{} · {} {} · {} {}", s(c, "name"), s(c, "ld"), s(c, "mc"), t("código"), c["code"]), true);
        let k = &c["cause"];
        fila(ui, ROJO.gamma_multiply(0.5), |ui| {
            dato(ui, &format!("{} {}", t("Causa probable:"), t(s(k, "t"))), 13.5, tm().tx, true);
            normal(ui, s(k, "d"));
            if !s(k, "hint").is_empty() {
                ui.label(egui::RichText::new(s(k, "hint")).monospace().color(tm().m));
            }
        });
        etiqueta(ui, "Últimas líneas del registro");
        let cola = lista(&c["tail"]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
        registro(ui, "clog", &cola, 220.0, true);
        pie(ui, |ui| {
            if boton(ui, "Cerrar") {
                a.cierra();
            }
            let id = s(c, "id");
            let act = match s(k, "id") { "ram" | "java" => "Opciones de la instancia", "mods" => "Gestor de mods", "auth" => "Ir a Ajustes", _ => "" };
            if !act.is_empty() && principal(ui, act) {
                match s(k, "id") {
                    "mods" => a.mods_de(id),
                    "auth" => {
                        a.cierra();
                        a.ve(Pag::Ajustes);
                    }
                    _ => a.opciones_de(id),
                }
            }
            if !s(c, "help").is_empty() && boton(ui, "Cómo arreglarlo") {
                a.ayuda(s(c, "help"));
            }
            if !s(c, "report").is_empty() && boton(ui, "Ver crash-report") {
                a.orden("log:open", c["report"].clone());
            }
            if si(ui, !a.jugando, |ui| boton(ui, "Jugar en modo seguro")) {
                a.cierra();
                a.lanzar_en(id, json!({"safe": true}));
            }
            if boton(ui, "Abrir registro") {
                a.orden("log:open", c["file"].clone());
            }
            if boton(ui, "Copiar") {
                paginas::copiar_texto(a, cola.clone(), "Registro copiado");
            }
        });
    }
}
fn registro(ui: &mut Ui, id: &str, txt: &str, alto: f32, abajo: bool) {
    egui::Frame::new().fill(Color32::from_rgb(6, 8, 12)).corner_radius(redondeo(12.0)).inner_margin(12.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ScrollArea::both().id_salt(id).max_height(alto).auto_shrink([false, true]).stick_to_bottom(abajo).show(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(txt).monospace().size(11.5).color(Color32::from_rgb(0xc3, 0xca, 0xd9))).extend().selectable(true));
        });
    });
}

// ---- Instalar del catálogo ----
fn fila_version(ui: &mut Ui, v: &Version, on: bool, rec: bool, boton_n: Option<&str>) -> bool {
    let mc: Vec<&str> = v.mc.iter().rev().take(4).map(String::as_str).collect();
    let ld = v.ld.iter().filter_map(|l| cat::cargador(l)).collect::<Vec<_>>().join(", ");
    let d = format!("{} · MC {}{}{} · {}", v.num, mc.join(", "), if v.mc.len() > 4 { "…" } else { "" }, if ld.is_empty() { String::new() } else { format!(" · {ld}") }, fecha_iso(&v.fecha));
    let mut ya = false;
    let r = Fila { alto: 50.0, on, clic: true, lineas: &[(&v.nombre, 13.0, true), (&d, 11.5, false)], ..Default::default() }.ver(ui, |_, _| {}, |ui| {
        if let Some(n) = boton_n {
            ya = mini(ui, n, if rec { Tipo::Principal } else { Tipo::Normal });
        }
        if v.tipo == "beta" || v.tipo == "alpha" {
            insignia(ui, if v.tipo == "beta" { "Beta" } else { "Alpha" }, AMARILLO);
        }
        if rec {
            insignia(ui, "Recomendada", tm().ac);
        }
    });
    ya || r.clicked()
}
/// Versiones de Minecraft que aparecen, de la más nueva a la más vieja, con «Todas» delante.
fn filtro_mc<'a>(l: impl Iterator<Item = &'a Version>) -> Vec<(String, String)> {
    let mut m: Vec<&String> = l.flat_map(|v| &v.mc).filter(|m| cat::es_version(m)).collect::<HashSet<_>>().into_iter().collect();
    m.sort_by_key(|m| std::cmp::Reverse(cat::clave(m)));
    std::iter::once((String::new(), "Todas".to_string())).chain(m.into_iter().map(|m| (m.clone(), m.clone()))).collect()
}
pub struct VersionPack {
    h: Hit,
    l: Option<Espera<Result<Vec<Version>>>>,
    mc: Option<String>,
}
impl VersionPack {
    pub fn nueva(h: Hit) -> Self {
        Self { h, l: None, mc: None }
    }
}
impl Modal for VersionPack {
    fn titulo(&self) -> &'static str { "version-pack" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "puzzle", tm().ac, &format!("Versión de «{}»", self.h.t), "Filtra por versión de Minecraft y elige la versión del modpack", true);
        let id = self.h.id.clone();
        let l = match self.l.get_or_insert_with(|| a.espera(move |c| cat::versiones(c, &id, None))).ver() {
            None => return cargando(ui, "Cargando versiones…"),
            Some(Err(e)) => {
                let m = ErrorDescarga::nuevo(a, "No se pudieron cargar las versiones", &self.h.t, e);
                return a.abre(m);
            }
            Some(Ok(l)) => l,
        };
        let mcs = filtro_mc(l.iter());
        let f = self.mc.get_or_insert_with(|| if mcs.iter().any(|m| m.0 == a.sel.mc) { a.sel.mc.clone() } else { String::new() });
        campo_con(ui, "Versión de Minecraft", |ui| { selector(ui, "pmf", f, &mcs, 200.0); });
        let v: Vec<&Version> = l.iter().filter(|v| f.is_empty() || v.mc.contains(f)).collect();
        let rec = v.iter().position(|v| v.tipo == "release").unwrap_or(0);
        if v.is_empty() {
            suave(ui, "Ninguna versión coincide con ese filtro.");
        }
        let mut ya = None;
        virtuales(ui, v.len(), 50.0, 6.0, |ui, k| if fila_version(ui, v[k], false, k == rec, Some("Instalar")) {
            ya = Some(v[k].num.clone());
        });
        if let Some(num) = ya {
            let (h, id) = (self.h.clone(), self.h.id.clone());
            a.p.mods.estado.insert(id.clone(), "Instalando…".into());
            a.cierra();
            a.tarea(move |c| {
                // la ficha de la versión elegida: su identificador hace falta para descargarla
                let l = ipc::atender(c, "pack:versions", &json!(h.id))?;
                let v = lista(&l).iter().find(|x| x["num"] == num).ok_or_else(|| Error::new("Este modpack no tiene versiones"))?;
                ipc::atender(c, "pack", &json!({"id": h.id, "vid": v["id"]})).map(|r| (r, h.t))
            }, move |a, r| {
                a.p.mods.estado.remove(&id);
                match r {
                    Ok((r, n)) => {
                        a.leer_instancias();
                        let f = lista(&r["failed"]).len();
                        a.p.mods.estado.insert(id, "Instancia creada ✓".into());
                        a.flash(if f > 0 { format!("Faltan {f} archivos del modpack: la causa está en Ajustes → Juego → Informes de errores") } else { format!("Instancia «{n}» creada ✓") });
                    }
                    Err(e) => {
                        let m = ErrorDescarga::nuevo(a, "No se pudo instalar el modpack", "", &e);
                        a.abre(m);
                    }
                }
            });
        }
    }
}

/// Instala en una instancia y cuenta el resultado; los shaders pasan antes por su comprobación.
fn instalar_en(a: &mut App, h: Hit, v: Option<Version>, clase: String, i: Value) {
    let hecho = move |a: &mut App, i: Value| {
        let (id, tit, n) = (h.id.clone(), h.t.clone(), s(&i, "name").to_string());
        a.p.mods.estado.insert(id.clone(), "Instalando…".into());
        a.tarea(move |c| match &v { Some(v) => cat::instalar(c, &h, v, &clase, &i), None => cat::instalar_ultima(c, &h, &clase, &i) }, move |a, r| match r {
            Ok(()) => {
                a.p.mods.estado.insert(id, "Instalado ✓".into());
                a.flash(format!("Instalado en «{n}»"));
            }
            Err(e) => {
                a.p.mods.estado.remove(&id);
                let m = ErrorDescarga::nuevo(a, "No se pudo instalar", &tit, &e);
                a.abre(m);
            }
        });
    };
    hecho(a, i)
}
fn con_shaders(a: &mut App, clase: &str, i: Value, luego: impl FnOnce(&mut App, Value) + Send + 'static) {
    if clase != "shader" {
        return luego(a, i);
    }
    let d = json!({"id": i["id"], "names": ["iris", "oculus", "optifine"]});
    let vanilla = s(&i, "ld") == "Vanilla";
    a.pide("mods:has", d, move |a, r| {
        let hay = !vanilla && r.is_ok_and(|r| r.as_object().into_iter().flatten().any(|x| x.1 == true));
        if hay { luego(a, i) } else { a.abre(Shaders { i, luego: Some(Box::new(luego)), ya: None, error: String::new() }) }
    });
}
type Luego = Box<dyn FnOnce(&mut App, Value) + Send>;
struct Shaders {
    i: Value,
    luego: Option<Luego>,
    ya: Option<Espera<Result<Value>>>,
    error: String,
}
impl Modal for Shaders {
    fn titulo(&self) -> &'static str { "shaders" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        let (ld, mc, n) = (s(&self.i, "ld").to_string(), s(&self.i, "mc").to_string(), s(&self.i, "name").to_string());
        cab_inst(a, ui, &self.i.clone(), "Los shaders necesitan Iris", &format!("Esta instancia ({ld} {mc}) no lo tiene instalado"));
        suave(ui, "Sin Iris (o Oculus en Forge) Minecraft ignora los shaders. Elige cómo prepararlo:");
        if let Some(r) = self.ya.as_mut().and_then(|e| e.tomar()) {
            self.ya = None;
            match r {
                Ok(i) => {
                    a.leer_instancias();
                    a.cierra();
                    if let Some(f) = self.luego.take() {
                        f(a, i);
                    }
                    return;
                }
                Err(e) => self.error = e.msg,
            }
        }
        if self.ya.is_some() {
            return cargando(ui, "Instalando…");
        }
        let (forge, van) = (ld == "Forge", ld == "Vanilla");
        let sl: &[&str] = if forge { &["oculus", "embeddium"] } else { &["iris", "sodium"] };
        let prepara = |i: Option<Value>, sl: Vec<String>, mc: String| move |c: &std::sync::Arc<nova_core::Core>| -> Result<Value> {
            let i = match i { Some(i) => i, None => ipc::atender(c, "inst:save", &json!({"name": format!("Shaders {mc}"), "mc": mc, "ld": "Fabric", "type": "release", "custom": true}))? };
            let r = ipc::atender(c, "mods:bundle", &json!({"id": i["id"], "slugs": sl}))?;
            if lista(&r["failed"]).iter().any(|x| *x == *sl[0]) {
                return Err(Error::new(format!("No hay una versión de {} para Minecraft {mc} con ese cargador", sl[0])));
            }
            Ok(i)
        };
        if !van && principal(ui, &format!("Instalar {} en «{n}»", if forge { "Oculus y Embeddium" } else { "Iris y Sodium" })) {
            self.ya = Some(a.espera(prepara(Some(self.i.clone()), sl.iter().map(|x| x.to_string()).collect(), mc.clone())));
        }
        if principal(ui, &format!("Crear una instancia Fabric {mc} preparada para shaders")) {
            self.ya = Some(a.espera(prepara(None, vec!["iris".into(), "sodium".into()], mc)));
        }
        if boton(ui, "Instalar solo el shader (no se verá sin Iris)") {
            a.cierra();
            if let Some(f) = self.luego.take() {
                f(a, self.i.clone());
            }
        }
        if !self.error.is_empty() {
            texto(ui, &self.error, 12.0, ROJO, false);
        }
    }
}

/// Dos pasos: qué versión y en qué instancia.
pub struct Instalar {
    h: Hit,
    clase: String,
    l: Option<Espera<Result<Vec<Version>>>>,
    ld: String,
    mc: Option<String>,
    v: Option<Version>,
    paso2: bool,
    /// Instancia elegida; vacío = crear una nueva.
    inst: String,
    nombre: String,
    tocado: bool,
    mc_nueva: String,
}
impl Instalar {
    pub fn nuevo(h: Hit, clase: String) -> Self {
        Self { h, clase, l: None, ld: String::new(), mc: None, v: None, paso2: false, inst: String::new(), nombre: String::new(), tocado: false, mc_nueva: String::new() }
    }
    fn paso1(&mut self, a: &mut App, ui: &mut Ui) {
        let id = self.h.id.clone();
        let l = match self.l.get_or_insert_with(|| a.espera(move |c| cat::versiones(c, &id, None))).ver() {
            None => return cargando(ui, "Cargando versiones…"),
            Some(Err(e)) => {
                let m = ErrorDescarga::nuevo(a, "No se pudieron cargar las versiones", &self.h.t, e);
                return a.abre(m);
            }
            Some(Ok(l)) => l,
        };
        let mod_ = self.clase == "mod";
        let sirve = |v: &Version, ld: &str| !mod_ || v.ld.contains(&ld.to_lowercase()) && v.mc.iter().any(|m| a.cargadores.hay(ld, m));
        if mod_ {
            let lds: Vec<&str> = CARGADORES[1..].iter().copied().filter(|x| l.iter().any(|v| sirve(v, x))).collect();
            if lds.is_empty() {
                return drop(suave(ui, "Este mod no tiene versiones para Fabric, Forge ni NeoForge."));
            }
            if !lds.contains(&self.ld.as_str()) {
                self.ld = if lds.contains(&a.sel.ld.as_str()) { a.sel.ld.clone() } else { lds[0].into() };
            }
            etiqueta(ui, "Cargador");
            if let Some(k) = chips(ui, lds.iter().map(|k| (*k, k.to_string(), true)), &self.ld) {
                self.ld = k;
                self.v = None;
            }
        }
        let base: Vec<&Version> = l.iter().filter(|v| sirve(v, &self.ld)).collect();
        if base.is_empty() {
            return drop(suave(ui, "Esta descarga no tiene versiones disponibles."));
        }
        let mcs = filtro_mc(base.iter().copied());
        let f = self.mc.get_or_insert_with(|| a.sel.mc.clone());
        if !mcs.iter().any(|m| m.0 == *f) {
            f.clear();
        }
        etiqueta(ui, "Versión de Minecraft");
        if selector(ui, "wmf", f, &mcs, 200.0) {
            self.v = None;
        }
        let v: Vec<&Version> = base.into_iter().filter(|v| f.is_empty() || v.mc.contains(f)).collect();
        let rec = v.iter().position(|v| v.mc.contains(&a.sel.mc) && v.tipo == "release").or_else(|| v.iter().position(|v| v.mc.contains(&a.sel.mc))).or_else(|| v.iter().position(|v| v.tipo == "release")).unwrap_or(0);
        if self.v.is_none() {
            self.v = v.get(rec).map(|v| (*v).clone());
        }
        etiqueta(ui, if mod_ { "Versión del mod" } else { "Versión" });
        let mut pulsa = None;
        ScrollArea::vertical().id_salt("wvl").max_height(300.0).show(ui, |ui| virtuales(ui, v.len(), 50.0, 6.0, |ui, k| {
            let on = self.v.as_ref().is_some_and(|x| x.archivo == v[k].archivo);
            if fila_version(ui, v[k], on, k == rec, None) {
                pulsa = Some(v[k].clone());
            }
        }));
        if pulsa.is_some() {
            self.v = pulsa;
        }
        pie(ui, |ui| if si(ui, self.v.is_some(), |ui| principal(ui, "Siguiente")) {
            self.paso2 = true;
            self.inst = "?".into();
        });
    }
    fn paso2(&mut self, a: &mut App, ui: &mut Ui) {
        let Some(v) = self.v.clone() else { return };
        let mod_ = self.clase == "mod";
        // una instancia nueva: para shaders, Fabric (por Iris); para texturas basta con Vanilla
        let ld = match self.clase.as_str() { "mod" => self.ld.as_str(), "shader" => "Fabric", _ => "Vanilla" }.to_string();
        let comp: Vec<Value> = a.inst.iter().filter(|i| (!mod_ || s(i, "ld") == ld) && v.mc.iter().any(|m| i["mc"] == **m)).cloned().collect();
        let mut mcs: Vec<&String> = v.mc.iter().filter(|m| a.cargadores.hay(&ld, m)).collect();
        mcs.sort_by_key(|m| std::cmp::Reverse((cat::es_version(m), cat::clave(m))));
        if !mcs.contains(&&self.mc_nueva) {
            self.mc_nueva = if mcs.contains(&&a.sel.mc) { a.sel.mc.clone() } else { mcs.first().map(|m| m.to_string()).unwrap_or_default() };
        }
        if self.inst == "?" {
            self.inst = comp.iter().find(|i| i["id"] == *a.sel.inst).or(comp.first()).map(|i| s(i, "id").to_string()).unwrap_or_default();
        }
        if !self.tocado {
            self.nombre = format!("{} {}", if self.clase == "shader" { "Shaders" } else { &self.h.t }, self.mc_nueva).chars().take(40).collect();
        }
        dato(ui, &v.nombre, 13.5, tm().ac, true);
        if comp.is_empty() {
            suave(ui, "Todavía no tienes ninguna instancia compatible con esta versión. Crea una:");
        } else {
            etiqueta(ui, "Instancias compatibles");
            ScrollArea::vertical().id_salt("wil").max_height(260.0).show(ui, |ui| virtuales(ui, comp.len() + 1, 48.0, 6.0, |ui, k| {
                let (id, n, d) = match comp.get(k) { Some(i) => (s(i, "id"), s(i, "name").to_string(), format!("{} · {}", s(i, "ld"), s(i, "mc"))), None => ("", t("Crear una instancia nueva"), String::new()) };
                if (Fila { alto: 48.0, on: self.inst == id, clic: true, lineas: &[(&n, 13.0, true), (&d, 11.5, false)], ..Default::default() }).ver(ui, |_, _| {}, |_| {}).clicked() {
                    self.inst = id.into();
                }
            }));
        }
        if self.inst.is_empty() {
            campo_con(ui, "Nombre", |ui| { let w = ui.available_width(); self.tocado |= campo_de(ui, "wnm", &mut self.nombre, "", w, 40, false).changed(); });
            campo_con(ui, "Versión de Minecraft", |ui| { selector(ui, "wmc", &mut self.mc_nueva, &mcs.iter().map(|m| (m.to_string(), m.to_string())).collect::<Vec<_>>(), 200.0); });
        }
        pie(ui, |ui| {
            if principal(ui, "Instalar") {
                let i = if self.inst.is_empty() {
                    if self.mc_nueva.is_empty() {
                        return a.flash(format!("Este mod no tiene una versión de Minecraft compatible con {ld}"));
                    }
                    let r = a.ya("inst:save", json!({"name": self.nombre.trim(), "mc": self.mc_nueva, "ld": ld, "type": "release"}));
                    a.leer_instancias();
                    match r { Ok(i) => i, Err(e) => return a.flash(e.msg) }
                } else {
                    a.instancia(&self.inst).cloned().unwrap_or_default()
                };
                a.cierra();
                let (h, k) = (self.h.clone(), self.clase.clone());
                con_shaders(a, &self.clase, i, move |a, i| instalar_en(a, h, Some(v), k, i));
            }
            if boton(ui, "Atrás") {
                self.paso2 = false;
            }
        });
    }
}
impl Modal for Instalar {
    fn titulo(&self) -> &'static str { "instalar" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        let p = if self.paso2 { "Paso 2 de 2 · Elige dónde instalarlo" } else if self.clase == "mod" { "Paso 1 de 2 · Elige la versión del mod y el cargador" } else { "Paso 1 de 2 · Elige la versión y la versión de Minecraft" };
        cab(a, ui, "puzzle", tm().ac, &format!("Instalar «{}»", self.h.t), p, true);
        if self.paso2 { self.paso2(a, ui) } else { self.paso1(a, ui) }
    }
}
type Encontrados = (Vec<Hit>, u64);
/// Catálogo para una instancia concreta, con lo que ya tiene marcado.
pub struct Anadir {
    i: Value,
    clase: String,
    q: String,
    l: Vec<Hit>,
    total: u64,
    busca: Option<Espera<Result<Encontrados>>>,
    en: Option<f64>,
    tiene: Option<Espera<Result<Value>>>,
    error: String,
}
impl Anadir {
    pub fn nuevo(a: &mut App, i: Value) -> Self {
        a.p.mods.estado.clear();
        let mut x = Self { i, clase: "mod".into(), q: String::new(), l: vec![], total: 0, busca: None, en: None, tiene: None, error: String::new() };
        x.buscar(a, false);
        x
    }
    fn buscar(&mut self, a: &App, mas: bool) {
        self.en = None;
        self.error.clear();
        if !mas {
            self.l.clear();
            let d = json!({"id": self.i["id"], "dir": cat::carpeta(&self.clase)});
            self.tiene = Some(a.espera(move |c| ipc::atender(c, "mods:projects", &d)));
        }
        let b = Busca { cf: false, clase: self.clase.clone(), q: self.q.trim().into(), cat: String::new(), orden: "relevance".into(), desde: self.l.len(), para: Some((s(&self.i, "mc").into(), s(&self.i, "ld").into())), fresco: false };
        self.busca = Some(a.espera(move |c| cat::buscar(c, &b)));
    }
}
impl Modal for Anadir {
    fn titulo(&self) -> &'static str { "anadir" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        let i = self.i.clone();
        cab_inst(a, ui, &i, &format!("Añadir a «{}»", s(&i, "name")), &format!("{} · Minecraft {}", s(&i, "ld"), s(&i, "mc")));
        ui.horizontal_wrapped(|ui| {
            if mini(ui, "‹ Volver a la instancia", Tipo::Normal) {
                a.mods_de(s(&i, "id"));
            }
            if let Some(k) = chips(ui, cat::CLASES.iter().filter(|x| x.0 != "modpack").map(|x| (x.0, x.1.to_string(), true)), &self.clase) {
                self.clase = k;
                self.buscar(a, false);
            }
        });
        let ahora = ui.input(|i| i.time);
        let w = ui.available_width();
        if campo(ui, "adq", &mut self.q, "Buscar…", w).changed() {
            self.en = Some(ahora + 0.35);
        }
        if let Some(e) = self.en {
            if e <= ahora { self.buscar(a, false) } else { ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(e - ahora)) }
        }
        if let Some(r) = self.busca.as_mut().and_then(|e| e.tomar()) {
            self.busca = None;
            match r {
                Ok((l, n)) => {
                    self.l.extend(l);
                    self.total = n;
                }
                Err(e) => self.error = e.msg,
            }
        }
        if !self.error.is_empty() {
            texto(ui, &format!("{} {}", t("Error de conexión:"), t(&self.error)), 12.0, ROJO, false);
        } else if self.busca.is_some() && self.l.is_empty() {
            cargando(ui, "Buscando…");
        } else {
            dato(ui, &if self.l.is_empty() { t("Sin resultados.") } else { format!("{} {} {}", self.total, t("resultados para"), s(&i, "mc")) }, 12.0, tm().m, false);
        }
        let v = match self.tiene.as_mut().and_then(|e| e.ver()) { Some(Ok(v)) => v.clone(), _ => Value::Null };
        let solo = |x: &str| x.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
        let archivos: Vec<String> = lista(&v["files"]).iter().filter_map(|f| f.as_str().map(solo)).collect();
        let tiene = |h: &Hit| lista(&v["ids"]).iter().any(|x| *x == *h.id) || { let k = solo(&h.slug); k.len() >= 5 && archivos.iter().any(|f| f.contains(&k)) };
        let mut ya = None;
        virtuales(ui, self.l.len(), 56.0, 6.0, |ui, k| {
            let h = &self.l[k];
            let e = a.p.mods.estado.get(&h.id).cloned().or_else(|| tiene(h).then(|| "Instalado ✓".into()));
            Fila { alto: 56.0, lado: 38.0, lineas: &[(&h.t, 13.0, true), (&h.d, 11.5, false)], ..Default::default() }.ver(ui, |ui, q| if !a.img.pintar(ui.painter(), q, &h.i, 8.0, Color32::WHITE) { cuadro_en(ui, q, "puzzle", tm().m) }, |ui| {
                if si(ui, e.is_none(), |ui| mini(ui, e.as_deref().unwrap_or("Instalar"), Tipo::Principal)) {
                    ya = Some(h.clone());
                }
            });
        });
        if (self.l.len() as u64) < self.total && self.busca.is_none() && mini(ui, "Cargar más", Tipo::Normal) {
            self.buscar(a, true);
        }
        if let Some(h) = ya {
            let k = self.clase.clone();
            con_shaders(a, &self.clase, i, move |a, i| instalar_en(a, h, None, k, i));
        }
    }
}

// ---- Archivos soltados ----
type Pedido = Option<Espera<Result<Value>>>;
type Soltado = (Value, String, String, Pedido, Option<Result<Value>>);
/// Por archivo: sus datos, qué es, a qué instancia va, la instalación en marcha y cómo acabó.
pub struct Soltados {
    l: Vec<Soltado>,
}
const QUE_ES: [(&str, &str); 6] = [("mod", "Mod"), ("shader", "Shader"), ("resource", "Texturas"), ("modpack", "Modpack / instancia"), ("unknown", "No sé qué es"), ("skip", "No instalar")];
impl Soltados {
    pub fn nuevo(a: &App, v: Value) -> Self {
        let def = a.instancia(&a.sel.inst).or(a.inst.first()).map_or("", |i| s(i, "id"));
        Self { l: lista(&v).iter().map(|x| (x.clone(), if QUE_ES.iter().any(|q| q.0 == s(x, "kind")) { s(x, "kind").into() } else { "skip".into() }, def.to_string(), None, None)).collect() }
    }
}
impl Modal for Soltados {
    fn titulo(&self) -> &'static str { "soltados" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "dl", tm().ac, "Instalar archivos", "Elige qué es cada uno y dónde ponerlo", true);
        let insts: Vec<(String, String)> = a.inst.iter().map(|i| (s(i, "id").into(), s(i, "name").into())).collect();
        let en_marcha = self.l.iter().any(|x| x.3.is_some());
        let mut acaba = false;
        for (k, (x, que, inst, pide, res)) in self.l.iter_mut().enumerate() {
            if let Some(r) = pide.as_mut().and_then(|e| e.tomar()) {
                if let Err(e) = &r {
                    a.flash(e.msg.clone());
                }
                (*pide, *res, acaba) = (None, Some(r), true);
            }
            let sub = tamano(x["size"].as_u64().unwrap_or(0));
            ui.push_id(k, |ui| Fila { alto: 56.0, lineas: &[(s(x, "name"), 13.0, true), (&sub, 11.5, false)], ..Default::default() }.ver(ui, |_, _| {}, |ui| {
                match (&pide, &res) {
                    (Some(_), _) => drop(suave(ui, "Instalando…")),
                    (_, Some(Ok(_))) => drop(dato(ui, "✓", 16.0, tm().ac, true)),
                    (_, Some(Err(_))) => drop(dato(ui, "✕", 16.0, ROJO, true)),
                    _ => {
                        if que != "modpack" && que != "skip" {
                            selector(ui, "i", inst, &insts, 170.0);
                        }
                        selector(ui, "k", que, &QUE_ES.map(|x| (x.0.into(), x.1.into())), 160.0);
                    }
                }
            }));
        }
        if acaba && !self.l.iter().any(|x| x.3.is_some()) {
            a.leer_instancias();
            let (bien, mal) = self.l.iter().filter_map(|x| x.4.as_ref()).fold((0, 0), |(b, m), r| if r.is_ok() { (b + 1, m) } else { (b, m + 1) });
            if mal == 0 {
                a.cierra();
                a.flash(format!("{bien} {}", t(if bien == 1 { "archivo instalado" } else { "archivos instalados" })));
            }
        }
        pie(ui, |ui| {
            if self.l.iter().any(|x| x.4.is_some()) {
                if principal(ui, "Cerrar") {
                    a.cierra();
                }
                return;
            }
            if si(ui, !en_marcha, |ui| principal(ui, "Instalar")) {
                for (x, que, inst, pide, _) in self.l.iter_mut().filter(|x| x.1 != "skip") {
                    let d = json!({"path": x["path"], "kind": que, "inst": inst});
                    *pide = Some(a.espera(move |c| ipc::atender(c, "drop:install", &d)));
                }
            }
            if boton(ui, "Cancelar") {
                a.cierra();
            }
        });
    }
}

// ---- Herramientas ----
pub struct Diagnostico {
    id: String,
    r: Espera<Result<Value>>,
}
impl Diagnostico {
    pub fn nuevo(a: &App, id: &str) -> Self {
        let id = if id.is_empty() { a.instancia(&a.sel.inst).or(a.inst.first()).map_or("", |i| s(i, "id")) } else { id }.to_string();
        let d = json!(id);
        Self { r: a.espera(move |c| ipc::atender(c, "diag:run", &d)), id }
    }
}
impl Modal for Diagnostico {
    fn titulo(&self) -> &'static str { "diagnostico" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "info", tm().ac, "Diagnóstico", "Revisión de tu equipo", true);
        let r = match self.r.ver() {
            None => return cargando(ui, "Comprobando conexión, memoria, Java y espacio en disco…"),
            Some(Err(e)) => return drop(texto(ui, &e.msg, 13.0, ROJO, false)),
            Some(Ok(r)) => r.clone(),
        };
        let l = lista(&r["checks"]);
        let n = |k: &str| l.iter().filter(|c| c["level"] == k).count();
        let (mal, av) = (n("bad"), n("warn"));
        let txt = if mal > 0 { t(&if mal == 1 { "1 problema por resolver".to_string() } else { format!("{mal} problemas por resolver") }) } else if av > 0 { t(&if av == 1 { "1 aviso".to_string() } else { format!("{av} avisos") }) } else { t("Todo en orden") };
        let nom = s(&r, "name");
        aviso(ui, if mal > 0 { ROJO } else if av > 0 { AMARILLO } else { tm().ac }, &if nom.is_empty() { txt } else { format!("{txt} · {nom}") });
        for c in l {
            let (col, m) = match s(c, "level") { "bad" => (ROJO, "✕"), "warn" => (AMARILLO, "!"), _ => (tm().ac, "✓") };
            fila(ui, if col == tm().ac { tm().l } else { col.gamma_multiply(0.4) }, |ui| ui.horizontal_top(|ui| {
                dato(ui, m, 15.0, col, true);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    texto(ui, s(c, "t"), 13.0, tm().tx, true);
                    suave(ui, s(c, "d"));
                    if c["act"]["k"] != "gpu" && s(c, "help").is_empty() {
                        return;
                    }
                    ui.horizontal(|ui| {
                        if c["act"]["k"] == "gpu" && mini(ui, s(&c["act"], "label"), Tipo::Principal) {
                            match a.ya("inst:update", json!({"id": c["act"]["inst"], "patch": {"gpu": "high"}})) {
                                Ok(_) => {
                                    a.flash("Gráfica dedicada activada para esta instancia ✓");
                                    *self = Self::nuevo(a, &self.id);
                                }
                                Err(e) => a.flash(e.msg),
                            }
                        }
                        if !s(c, "help").is_empty() && mini(ui, "Cómo arreglarlo", Tipo::Normal) {
                            a.ayuda(s(c, "help"));
                        }
                    });
                });
            }));
        }
        let inf = format!("Nova Launcher Rust {}\n{}", env!("CARGO_PKG_VERSION"), s(&r, "text"));
        pie(ui, |ui| {
            if principal(ui, "Cerrar") {
                a.cierra();
            }
            if boton(ui, "Repetir") {
                *self = Self::nuevo(a, &self.id);
            }
            if boton(ui, "Reportar un error") {
                incidencia(a, "Problema detectado en el diagnóstico", &inf);
            }
            if boton(ui, "Copiar informe") {
                paginas::copiar_texto(a, inf.clone(), "Informe copiado");
            }
        });
    }
}
pub struct Limpieza {
    r: Espera<Result<Value>>,
    no: HashSet<String>,
    ya: Option<Espera<Result<Value>>>,
}
impl Limpieza {
    pub fn nueva(a: &App) -> Self {
        Self { r: a.espera(|c| ipc::atender(c, "clean:scan", &Value::Null)), no: HashSet::new(), ya: None }
    }
}
impl Modal for Limpieza {
    fn titulo(&self) -> &'static str { "limpieza" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "bolt", tm().ac, "Limpieza de espacio", "Busca lo que ya no usa ninguna instancia", true);
        if let Some(r) = self.ya.as_mut().and_then(|e| e.tomar()) {
            a.cierra();
            return a.flash(match r { Ok(r) => format!("{} {}", t("Espacio liberado:"), tamano(r["freed"].as_u64().unwrap_or(0))), Err(e) => e.msg });
        }
        let r = match self.r.ver() {
            None => return cargando(ui, "Buscando archivos que ya no hacen falta…"),
            Some(Err(e)) => return drop(texto(ui, &e.msg, 13.0, ROJO, false)),
            Some(Ok(r)) => r,
        };
        let tam = |c: &Value| c["size"].as_u64().unwrap_or(0);
        let l: Vec<&Value> = lista(&r["cats"]).iter().filter(|c| tam(c) > 0).collect();
        if l.is_empty() {
            aviso(ui, tm().ac, "Todo limpio: no hay nada que borrar");
            return cerrar_pie(a, ui, "Cerrar");
        }
        let abierto = r["running"] == true;
        if abierto {
            aviso(ui, AMARILLO, "Minecraft está abierto: ciérralo para poder limpiar");
        }
        for c in &l {
            let id = s(c, "id");
            fila(ui, tm().l, |ui| {
                ui.horizontal(|ui| {
                    let mut on = !self.no.contains(id);
                    ui.set_height(22.0);
                    if casilla(ui, &mut on, s(c, "title")) {
                        if on { self.no.remove(id); } else { self.no.insert(id.into()); }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| dato(ui, &tamano(tam(c)), 13.0, tm().tx, true));
                });
                suave(ui, s(c, "desc"));
                let m = lista(&c["sample"]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" · ");
                corto(ui, &format!("{} {} · {m}", c["count"], t(if c["count"] == 1 { "elemento" } else { "elementos" })), 11.5, tm().m, false);
            });
        }
        let si_: Vec<&&Value> = l.iter().filter(|c| !self.no.contains(s(c, "id"))).collect();
        let tot: u64 = si_.iter().map(|c| tam(c)).sum();
        let ids: Vec<Value> = si_.iter().map(|c| c["id"].clone()).collect();
        pie(ui, |ui| {
            let n = if self.ya.is_some() { t("Limpiando…") } else if tot > 0 { format!("{} {}", t("Liberar"), tamano(tot)) } else { t("Liberar espacio") };
            if si(ui, tot > 0 && !abierto && self.ya.is_none(), |ui| principal(ui, &n)) {
                self.ya = Some(a.espera(move |c| ipc::atender(c, "clean:run", &json!(ids))));
            }
            if boton(ui, "Cerrar") {
                a.cierra();
            }
        });
    }
}
#[derive(Default)]
pub struct Legal(Option<String>);
impl Modal for Legal {
    fn titulo(&self) -> &'static str { "legal" }
    fn ancho(&self) -> f32 { 640.0 }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "info", tm().ac, "Aviso legal", "Quién hace Nova Launcher y sus licencias de terceros", true);
        normal(ui, "Nova Launcher Rust es un proyecto de JustMarcoDev, dirigido por Astrion Studio.");
        normal(ui, "No tiene ninguna relación con Mojang Studios ni con Microsoft: no está afiliado, aprobado ni patrocinado por ellos. Minecraft es una marca registrada de Mojang Studios.");
        match &self.0 {
            None => if boton(ui, "Licencias de terceros") {
                self.0 = a.ya("notices", Value::Null).ok().and_then(|v| v.as_str().map(String::from));
            },
            Some(x) => {
                // el texto es largo: solo se componen las líneas que se ven
                let l: Vec<&str> = x.lines().collect();
                egui::Frame::new().fill(Color32::from_rgb(6, 8, 12)).corner_radius(redondeo(12.0)).inner_margin(12.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ScrollArea::both().id_salt("lic").max_height(300.0).auto_shrink([false, true]).show_rows(ui, ui.fonts_mut(|f| f.row_height(&egui::FontId::monospace(11.0))), l.len(), |ui, r| for i in r {
                        ui.add(egui::Label::new(egui::RichText::new(l[i]).monospace().size(11.0)).extend());
                    });
                });
            }
        }
        cerrar_pie(a, ui, "Aceptar");
    }
}
pub struct Restablecer;
impl Modal for Restablecer {
    fn titulo(&self) -> &'static str { "restablecer" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "refresh", ROJO, "Restablecer el launcher", "Volverá a estar como la primera vez", true);
        aviso(ui, ROJO, "Se borrarán instancias, mundos, mods, perfiles y ajustes, y el launcher se reiniciará. Las cuentas de Microsoft se conservan.");
        texto(ui, "Esto no se puede deshacer.", 13.0, tm().tx, true);
        pie(ui, |ui| {
            if mini(ui, "Restablecer todo", Tipo::Peligro) {
                a.orden("app:reset", Value::Null);
            }
            if boton(ui, "Cancelar") {
                a.cierra();
            }
        });
    }
}

// ---- Buscador (Ctrl+K) ----
#[derive(Default)]
pub struct Paleta {
    q: String,
    sel: usize,
    mods: Vec<String>,
    en: Option<f64>,
    busca: Option<Espera<Vec<String>>>,
}
enum Ir {
    Pagina(Pag),
    Version(String, String),
    Instancia(Value),
    Ajuste(&'static str, &'static str),
    Mod(String),
}
impl Paleta {
    fn lista(&self, a: &App) -> Vec<(&'static str, String, String, Ir)> {
        let q = self.q.trim().to_lowercase();
        let m = |s: &str| q.is_empty() || s.to_lowercase().contains(&q);
        let mut o: Vec<_> = PAGINAS.iter().filter(|p| m(&t(p.1))).map(|p| ("Páginas", t(p.1), t("Ir a esta pestaña"), Ir::Pagina(p.0))).collect();
        if !q.is_empty() {
            o.extend(a.versiones.iter().filter(|v| v.0.to_lowercase().contains(&q)).take(6).map(|v| ("Versiones", format!("Minecraft {}", v.0), TIPOS.iter().find(|x| x.0 == v.1).map_or("", |x| x.1).into(), Ir::Version(v.0.clone(), v.1.clone()))));
            o.extend(a.inst.iter().filter(|i| m(s(i, "name")) || m(s(i, "mc")) || m(s(i, "ld"))).take(5).map(|i| ("Instancias", s(i, "name").into(), format!("{} {}", s(i, "ld"), s(i, "mc")), Ir::Instancia(i.clone()))));
            o.extend(ajustes::todas().filter(|x| m(&t(x.2)) || m(&t(x.3))).map(|x| ("Ajustes", t(x.2), t(x.1), Ir::Ajuste(x.0, x.2))));
        }
        o.truncate(12);
        o.extend(self.mods.iter().map(|x| ("Mods", x.clone(), t("Buscar en Modrinth"), Ir::Mod(x.clone()))));
        o.truncate(16);
        o
    }
    /// Devuelve `false` al cerrarse.
    pub fn ui(&mut self, a: &mut App, ctx: &Context) -> bool {
        let ahora = ctx.input(|i| i.time);
        if self.en.is_some_and(|e| e <= ahora) {
            self.en = None;
            let b = Busca { cf: false, clase: "mod".into(), q: self.q.trim().into(), cat: String::new(), orden: "relevance".into(), desde: 0, para: None, fresco: false };
            self.busca = Some(a.espera(move |c| cat::buscar(c, &b).map(|r| r.0.into_iter().take(5).map(|h| h.t).collect()).unwrap_or_default()));
        } else if let Some(e) = self.en {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(e - ahora));
        }
        if let Some(l) = self.busca.as_mut().and_then(|e| e.tomar()) {
            self.mods = l;
        }
        let l = self.lista(a);
        self.sel = self.sel.min(l.len().saturating_sub(1));
        let (mut ir, mut mueve) = (None, false);
        ctx.input_mut(|i| {
            let m = egui::Modifiers::NONE;
            if i.consume_key(m, Key::ArrowDown) {
                self.sel = (self.sel + 1).min(l.len().saturating_sub(1));
                mueve = true;
            }
            if i.consume_key(m, Key::ArrowUp) {
                self.sel = self.sel.saturating_sub(1);
                mueve = true;
            }
            if i.consume_key(m, Key::Enter) {
                ir = Some(self.sel);
            }
        });
        let r = egui::Modal::new(egui::Id::unique("paleta")).backdrop_color(Color32::from_black_alpha(150)).frame(caja_flotante(16.0)).show(ctx, |ui| {
            ui.set_width(600.0);
            let r = campo(ui, "pq", &mut self.q, "Busca versiones, mods, instancias o ajustes…", 600.0);
            if !r.has_focus() {
                r.request_focus();
            }
            if r.changed() {
                self.sel = 0;
                self.mods.clear();
                self.busca = None;
                self.en = (self.q.trim().chars().count() >= 2).then_some(ahora + 0.35);
            }
            if l.is_empty() {
                suave(ui, "Sin resultados");
            }
            ScrollArea::vertical().id_salt("pr").max_height(380.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let mut g = "";
                for (k, x) in l.iter().enumerate() {
                    if g != x.0 {
                        g = x.0;
                        etiqueta(ui, g);
                    }
                    let r = Fila { alto: 38.0, on: k == self.sel, clic: true, lineas: &[(&x.1, 13.0, true)], ..Default::default() }.ver(ui, |_, _| {}, |ui| drop(dato(ui, &x.2, 11.5, tm().m, false)));
                    if r.clicked() {
                        ir = Some(k);
                    }
                    if mueve && k == self.sel {
                        r.scroll_to_me(None);
                    }
                }
            });
            suave(ui, "↑ ↓ moverse · Enter abrir · Esc cerrar");
        });
        if let Some(x) = ir.and_then(|k| l.into_iter().nth(k)) {
            match x.3 {
                Ir::Pagina(p) => a.ve(p),
                Ir::Version(v, k) => {
                    a.elige(&v, &k, None, "");
                    a.ve(Pag::Inicio);
                }
                Ir::Instancia(i) => {
                    a.elige_inst(&i);
                    a.ve(Pag::Inicio);
                }
                Ir::Ajuste(sec, tit) => ajustes::saltar(a, sec, tit),
                Ir::Mod(q) => paginas::buscar_mod(a, &q),
            }
            return false;
        }
        !r.backdrop_response.clicked()
    }
}
#[cfg(test)]
#[path = "pruebas.rs"]
mod pruebas;
