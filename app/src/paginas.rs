//! Las páginas del launcher, menos Ajustes.
use crate::app::*;
use crate::catalogo::{self as cat, Busca, Hit};
use crate::controles::*;
use crate::idioma::t;
use crate::imagenes::SOMBRA;
use crate::{ajustes, icono, mas, mas_ventanas, ventanas};
use egui::{pos2, vec2, Align, Align2, Color32, FontId, Layout, Margin, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use nova_core::{ipc, Core};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub struct Noticia {
    t: String,
    d: String,
    i: String,
}
pub fn noticias(c: &Arc<Core>) -> (Vec<Noticia>, bool) {
    const B: &str = "https://launchercontent.mojang.com";
    let r = ipc::atender(c, "http", &json!({"url": format!("{B}/v2/javaPatchNotes.json")})).unwrap_or_default();
    let mut l: Vec<&Value> = r["entries"].as_array().into_iter().flatten().collect();
    l.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
    let v: Vec<Noticia> = l.into_iter().take(8).map(|e| {
        let i = e["image"]["url"].as_str().unwrap_or("");
        Noticia {
            t: format!("{} {}", if e["type"] == "release" { "Minecraft" } else { "Snapshot" }, e["version"].as_str().unwrap_or("")),
            d: e["shortText"].as_str().unwrap_or("").into(),
            i: if i.is_empty() { String::new() } else if i.starts_with("https://") { format!("{i}{SOMBRA}") } else { format!("{B}/{}{SOMBRA}", i.trim_start_matches('/')) },
        }
    }).collect();
    if !v.is_empty() {
        return (v, true);
    }
    let n = |t: &str, d: &str| Noticia { t: t.into(), d: d.into(), i: String::new() };
    (vec![n("Java automático", "Cada versión usa el Java correcto sin que hagas nada."), n("Mods y modpacks", "El catálogo de Modrinth, con sus dependencias.")], false)
}

#[derive(Default)]
pub struct Paginas {
    /// Menú para elegir versión, en Inicio.
    pub abierto: bool,
    pub vq: String,
    pub mods: Catalogo,
    pub consola: Consola,
    pub ayuda: Ayuda,
    pub mas: mas::Mas,
    iq: String,
    etiqueta: String,
}
pub struct Catalogo {
    cf: bool,
    pub clase: String,
    pub q: String,
    cat: String,
    orden: String,
    compat: [bool; 4],
    l: Vec<Hit>,
    total: u64,
    turno: u64,
    buscar_en: Option<f64>,
    para: Option<(String, String)>,
    info: String,
    pub estado: HashMap<String, String>,
}
impl Default for Catalogo {
    fn default() -> Self {
        Self { cf: false, clase: "mod".into(), q: String::new(), cat: String::new(), orden: "relevance".into(), compat: [true, false, true, true], l: vec![], total: 0, turno: 0, buscar_en: None, para: None, info: String::new(), estado: HashMap::new() }
    }
}
pub struct Consola {
    q: String,
    nivel: String,
    seguir: bool,
    /// Líneas que pasan el filtro; se recalcula cuando algo cambia.
    vis: Option<Vec<u32>>,
    n: (usize, usize),
}
impl Default for Consola {
    fn default() -> Self {
        Self { q: String::new(), nivel: "all".into(), seguir: true, vis: None, n: (0, 0) }
    }
}
impl Consola {
    pub fn cambio(&mut self) {
        self.vis = None;
    }
}
#[derive(Default)]
pub struct Ayuda {
    q: String,
    abierta: String,
    ir: bool,
}
impl Ayuda {
    pub fn abrir(&mut self, id: &str) {
        self.abierta = id.into();
        self.q.clear();
        self.ir = true;
    }
}

pub fn entrar(a: &mut App, p: Pag) {
    a.img.vaciar();
    mas::cargar(a, p);
    if p == Pag::Ajustes {
        a.aj.menu.olvidar();
    }
    if p != Pag::Mods {
        a.p.mods.l = vec![];
    } else {
        a.p.mods.estado.clear();
        buscar(a, false, false);
    }
}

pub fn ui(a: &mut App, ui: &mut Ui) {
    let p = a.pag;
    let m = Margin::symmetric((26.0 * tm().d) as i8, (22.0 * tm().d) as i8);
    if p == Pag::Consola {
        egui::Frame::new().inner_margin(m).show(ui, |ui| consola(a, ui));
        return;
    }
    ScrollArea::vertical().id_salt(p as u8).auto_shrink(false).show(ui, |ui| {
        egui::Frame::new().inner_margin(m).show(ui, |ui| {
            ui.set_width(ui.available_width());
            match p {
                Pag::Inicio => inicio(a, ui),
                Pag::Versiones => versiones(a, ui),
                Pag::Mods => mods(a, ui),
                Pag::Instancias => instancias(a, ui),
                Pag::Redes => redes(a, ui),
                Pag::Servidores => mas::servidores(a, ui),
                Pag::Mundos => mas::mundos(a, ui),
                Pag::Logros => mas::logros(a, ui),
                Pag::Perfil => mas::perfil(a, ui),
                Pag::Estadisticas => mas::estadisticas(a, ui),
                Pag::Skin => mas::skin(a, ui),
                Pag::Ayuda => ayuda(a, ui),
                _ => ajustes::ui(a, ui),
            }
        });
    });
}

// ---- Inicio ----
fn inicio(a: &mut App, ui: &mut Ui) {
    let g = tm();
    // aviso del creador para todos (una avería, por ejemplo)
    let av = a.remota["aviso"].clone();
    if av.is_object() && av["id"] != a.cfg["avisoVisto"] {
        aviso(ui, match av["nivel"].as_str() { Some("error") => ROJO, Some("aviso") => AMARILLO, _ => g.ac }, av["texto"].as_str().unwrap_or(""));
        if mini(ui, "Entendido", Tipo::Normal) {
            a.guarda(json!({"avisoVisto": av["id"]}));
        }
    }
    let n = a.cuenta()["name"].as_str().unwrap_or("").to_string();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        texto(ui, "Bienvenido de nuevo, Astronauta", 15.0, g.m, false);
        dato(ui, &n, 15.0, g.ac, true);
    });
    let alto = (ui.ctx().content_rect().height() * 0.5).clamp(330.0, 480.0);
    let (h, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::hover());
    a.hueco = Some(h);
    let b = Rect::from_center_size(pos2(h.center().x, h.bottom() - 78.0), vec2(410.0_f32.min(h.width()), 74.0));
    lanzar(a, ui, b);
    let e = Rect::from_min_size(pos2(b.left(), b.bottom() + 10.0), vec2(b.width(), 22.0));
    if !a.estado.is_empty() {
        let mut j = rico(&t(&a.estado), 12.0, g.m, false);
        j.wrap = egui::text::TextWrapping::truncate_at_width(b.width());
        let l = ui.painter().layout_job(j);
        ui.painter().galley(pos2(e.center().x - l.size().x / 2.0, e.top()), l, g.m);
    }
    if let Some(p) = a.pct {
        let r = Rect::from_min_size(pos2(e.left(), e.bottom() + 2.0), vec2(e.width(), 5.0));
        ui.painter().rect_filled(r, 3.0, Color32::from_white_alpha(24));
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * p.clamp(0.0, 1.0), 5.0)), 3.0, g.ac);
    }
    continuar(a, ui);

    let hay_n = a.cfg["showNews"] != false;
    let (hay_i, hay_e) = (a.cfg["showInst"] != false, a.cfg["showStatus"] != false);
    let ancho = ui.available_width();
    let lado = if hay_i || hay_e { if hay_n { 290.0 } else { ancho } } else { 0.0 };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        if hay_n {
            ui.allocate_ui_with_layout(vec2(ancho - lado - if lado > 0.0 { 16.0 } else { 0.0 }, 0.0), Layout::top_down(Align::Min), |ui| novedades(a, ui));
        }
        if lado > 0.0 {
            ui.allocate_ui_with_layout(vec2(lado, 0.0), Layout::top_down(Align::Min), |ui| {
                if hay_i {
                    tarjeta(ui, |ui| tus_instancias(a, ui));
                }
                if hay_e {
                    tarjeta(ui, |ui| estado(a, ui));
                }
            });
        }
    });
}

fn lanzar(a: &mut App, ui: &mut Ui, b: Rect) {
    let g = tm();
    let corte = b.right() - 62.0;
    let (iz, de) = (Rect::from_min_max(b.min, pos2(corte, b.bottom())), Rect::from_min_max(pos2(corte, b.top()), b.max));
    let jugar = ui.add_enabled_ui(!a.jugando, |ui| ui.interact(iz, ui.scope_id().with("jugar"), Sense::click())).inner;
    let elegir = ui.interact(de, ui.scope_id().with("elegir"), Sense::click());
    let s = format!("Minecraft {} con {}", a.sel.mc, a.sel.ld);
    let (l, sub) = (t("LANZAR JUEGO"), t(&s));
    jugar.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !a.jugando, format!("{l}: {sub}")));
    elegir.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t("Elegir versión")));
    let ac = if a.jugando { mezcla(g.ac, g.p2, 0.45) } else { g.ac };
    let radio = redondeo(22.0);
    let claro = |r: &egui::Response| if r.hovered() && r.enabled() { mezcla(Color32::WHITE, ac, 0.14) } else { ac };
    ui.painter().rect_filled(iz, egui::CornerRadius { ne: 0, se: 0, ..radio }, claro(&jugar));
    ui.painter().rect_filled(de, egui::CornerRadius { nw: 0, sw: 0, ..radio }, claro(&elegir));
    ui.painter().vline(corte, b.top() + 14.0..=b.bottom() - 14.0, Stroke::new(1.0, TINTA.gamma_multiply(0.3)));
    let c = pos2(b.left() + 42.0, b.center().y);
    ui.painter().circle_filled(c, 21.0, TINTA.gamma_multiply(0.16));
    icono::pintar(ui.painter(), c + vec2(1.0, 0.0), 22.0, "play", TINTA);
    ui.painter().text(pos2(b.left() + 78.0, b.center().y - 9.0), Align2::LEFT_CENTER, l, FontId::new(18.0, negrita()), TINTA);
    let mut j = rico(&sub, 12.0, TINTA, false);
    j.wrap = egui::text::TextWrapping::truncate_at_width(corte - b.left() - 86.0);
    let gl = ui.painter().layout_job(j);
    ui.painter().galley(pos2(b.left() + 78.0, b.center().y + 13.0 - gl.size().y / 2.0), gl, TINTA);
    icono::pintar(ui.painter(), de.center(), 20.0, "down", TINTA);
    for (r, q) in [(&jugar, iz), (&elegir, de)] {
        if r.has_focus() {
            ui.painter().rect_stroke(q.shrink(3.0), radio, Stroke::new(1.5, TINTA), StrokeKind::Inside);
        }
    }
    if jugar.clicked() {
        a.jugar();
    }
    if elegir.clicked() {
        a.p.abierto = !a.p.abierto;
    } else if a.p.abierto {
        elegir_version(a, ui, b);
    }
}

fn elegir_version(a: &mut App, ui: &mut Ui, b: Rect) {
    let ctx = ui.ctx().clone();
    let q = ctx.content_rect();
    let arriba = q.bottom() - b.bottom() < 330.0;
    let (pivote, y) = if arriba { (Align2::CENTER_BOTTOM, b.top() - 10.0) } else { (Align2::CENTER_TOP, b.bottom() + 10.0) };
    let r = egui::Area::new(egui::Id::unique("elegir-version")).order(egui::Order::Foreground).pivot(pivote).fixed_pos(pos2(b.center().x, y)).constrain_to(q.shrink(8.0)).show(&ctx, |ui| {
        caja_flotante(18.0).show(ui, |ui| {
            ui.set_width(b.width() - 36.0);
            ui.horizontal(|ui| {
                texto(ui, "Elegir versión", 15.0, tm().tx, true);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let s = format!("{} · {}", a.sel.mc, a.sel.ld);
                    insignia(ui, &s, tm().ac);
                });
            });
            etiqueta(ui, "Cargador");
            let s = a.sel.clone();
            if let Some(k) = chips(ui, CARGADORES.map(|k| (k, k.to_string(), a.cargadores.hay(k, &s.mc))), &s.ld) {
                a.sel.ld = k;
                a.sel.inst.clear();
                a.guarda_sel();
            }
            etiqueta(ui, "Tipo de versión");
            let tf = a.tf.clone();
            if let Some(k) = chips(ui, TIPOS.map(|x| (x.0, x.1.to_string(), true)), &tf) {
                a.tf = k;
            }
            etiqueta(ui, "Versión");
            let l = opciones_version(a, &a.tf, &a.sel.ld, &a.sel.mc);
            let mut v = a.sel.mc.clone();
            if selector(ui, "ver", &mut v, &l, b.width() - 60.0) {
                let tipo = a.versiones.iter().find(|x| x.0 == v).map_or(a.sel.tipo.clone(), |x| x.1.clone());
                a.elige(&v, &tipo, None, "");
            }
            if boton(ui, "Crear instancia con esto") {
                a.p.abierto = false;
                let m = ventanas::Crear::nueva(a);
                a.abre(m);
            }
        });
    }).response;
    let fuera = ctx.input(|i| i.pointer.any_pressed()) && !r.contains_pointer() && !ctx.pointer_interact_pos().is_some_and(|p| b.contains(p));
    if fuera && !egui::Popup::is_any_open(&ctx) {
        a.p.abierto = false;
    }
}
/// Versiones de ese tipo que admite el cargador; la actual siempre está.
pub fn opciones_version(a: &App, tipo: &str, ld: &str, mc: &str) -> Vec<(String, String)> {
    let mut l: Vec<(String, String)> = a.versiones.iter().filter(|v| (tipo == "all" || v.1 == tipo) && a.cargadores.hay(ld, &v.0)).map(|v| (v.0.clone(), v.0.clone())).collect();
    if !l.iter().any(|x| x.0 == mc) {
        l.insert(0, (mc.into(), mc.into()));
    }
    l
}

fn continuar(a: &mut App, ui: &mut Ui) {
    let w = &a.ultimo;
    let clave = format!("{}|{}|{}", w["inst"].as_str().unwrap_or(""), w["name"].as_str().unwrap_or(""), w["date"]);
    if !w.is_object() || a.cfg["contGone"] == *clave {
        return;
    }
    let s = format!("{} · {}", w["name"].as_str().unwrap_or(""), w["instName"].as_str().unwrap_or(""));
    let (id, mundo) = (w["inst"].as_str().unwrap_or("").to_string(), w["name"].as_str().unwrap_or("").to_string());
    let mut quitar = false;
    let r = Fila { alto: 54.0, clic: true, lado: 34.0, lineas: &[(&t("Continuar"), 13.0, true), (&s, 12.0, false)], ..Default::default() }
        .ver(ui, |ui, q| cuadro_en(ui, q, "play", tm().ac), |ui| quitar = boton_icono(ui, "x", 26.0, tm().m, "Quitar este botón").clicked());
    if quitar {
        a.guarda(json!({"contGone": clave}));
    } else if r.clicked() {
        a.lanzar(&id, &mundo);
    }
    ui.add_space(6.0);
}

fn novedades(a: &App, ui: &mut Ui) {
    let g = tm();
    ui.horizontal(|ui| {
        texto(ui, "Últimas novedades", 15.0, g.tx, true);
        if a.noticias_mojang {
            dato(ui, "Mojang", 11.0, g.m, false);
        }
    });
    let n = a.cfg["newsN"].as_u64().unwrap_or(4) as usize;
    let (w, sep) = (ui.available_width(), 10.0);
    let c = if w > 440.0 { 2 } else { 1 };
    let ancho = (w - sep * (c - 1) as f32) / c as f32;
    let l = &a.noticias[..n.min(a.noticias.len())];
    let filas = l.len().div_ceil(c);
    let (q, _) = ui.allocate_exact_size(vec2(w, (filas as f32 * (112.0 + sep) - sep).max(0.0)), Sense::hover());
    for (i, x) in l.iter().enumerate() {
        let r = Rect::from_min_size(q.min + vec2((i % c) as f32 * (ancho + sep), (i / c) as f32 * (112.0 + sep)), vec2(ancho, 112.0));
        ui.interact(r, ui.scope_id().with(("noticia", i)), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}. {}", x.t, x.d)));
        if !ui.is_rect_visible(r) {
            continue;
        }
        let radio = redondeo(14.0);
        if !a.img.pintar(ui.painter(), r, &x.i, radio.nw as f32, Color32::WHITE) {
            let tono = [g.ac, Color32::from_rgb(79, 140, 255), Color32::from_rgb(139, 92, 255), Color32::from_rgb(255, 159, 46)][i % 4];
            ui.painter().rect_filled(r, radio, mezcla(tono, g.p2, 0.16));
        }
        ui.painter().rect_stroke(r, radio, Stroke::new(1.0, g.l), StrokeKind::Inside);
        let j = |s: &str, tam: f32, col: Color32, neg: bool, n: usize| {
            let mut j = rico(&t(s), tam, col, neg);
            j.wrap = egui::text::TextWrapping { max_width: ancho - 26.0, max_rows: n, ..Default::default() };
            ui.painter().layout_job(j)
        };
        let d = j(&x.d, 11.5, Color32::from_rgb(0xc4, 0xca, 0xd8), false, 2);
        let b = j(&x.t, 13.5, Color32::WHITE, true, 1);
        let y = r.bottom() - 10.0 - d.size().y;
        let by = y - b.size().y;
        ui.painter().galley(pos2(r.left() + 13.0, y), d, g.m);
        ui.painter().galley(pos2(r.left() + 13.0, by), b, g.tx);
    }
}
fn icono_inst(i: &Value) -> (&'static str, Color32) {
    (icono::conocido(i["icon"].as_str().unwrap_or("box")).unwrap_or("box"), i["color"].as_str().and_then(color).unwrap_or(tm().ac))
}
fn tus_instancias(a: &mut App, ui: &mut Ui) {
    texto(ui, "Tus instancias", 14.0, tm().tx, true);
    if a.inst.is_empty() {
        suave(ui, "Aún no hay instancias. Elige una versión y pulsa Lanzar juego: se crea sola.");
        return;
    }
    let n = |i: &Value| (i["fav"] == true, i["lastPlayed"].as_u64().unwrap_or(0));
    let mut l: Vec<&Value> = a.inst.iter().collect();
    l.sort_by_key(|i| std::cmp::Reverse(n(i)));
    let mut ir = None;
    ui.spacing_mut().item_spacing.y = 6.0;
    for i in l.into_iter().take(6) {
        let on = if a.sel.inst.is_empty() { i["mc"] == *a.sel.mc && i["ld"] == *a.sel.ld && i["custom"] != true } else { i["id"] == *a.sel.inst };
        let (ic, c) = icono_inst(i);
        let s = |k: &str| i[k].as_str().unwrap_or("");
        let p = i["playMs"].as_u64().unwrap_or(0);
        let d = format!("{}{}", s("ld"), if p > 0 { format!(" · {}", jugado(p)) } else { String::new() });
        let nombre = format!("{}{}", s("name"), if i["fav"] == true { "  ★" } else { "" });
        let r = ui.push_id(s("id"), |ui| Fila { alto: 46.0, on, clic: true, lado: 28.0, lineas: &[(&nombre, 12.5, true), (&d, 11.0, false)], ..Default::default() }
            .ver(ui, |ui, q| cuadro_en(ui, q, ic, c), |ui| drop(dato(ui, s("mc"), 11.5, tm().m, false)))).inner;
        if r.clicked() {
            ir = Some(i.clone());
        }
    }
    if let Some(i) = ir {
        a.elige_inst(&i);
    }
}
fn estado(a: &App, ui: &mut Ui) {
    let g = tm();
    texto(ui, "Estado", 14.0, g.tx, true);
    let ms: u64 = a.inst.iter().filter_map(|i| i["playMs"].as_u64()).sum();
    let cuenta = if a.cuenta()["type"] == "microsoft" { "Microsoft" } else { "Offline" };
    let java = if a.cfg["javaPath"].as_str().unwrap_or("").is_empty() { "Automático" } else { "Personalizado" };
    for (k, v) in [("Cuenta", cuenta.to_string()), ("Memoria", format!("{} GB", a.cfg["ram"])), ("Java", t(java)), ("Tiempo jugado", jugado(ms)), ("Versión del launcher", env!("CARGO_PKG_VERSION").into())] {
        ui.horizontal(|ui| {
            ui.set_height(20.0);
            texto(ui, k, 12.5, g.m, false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| dato(ui, &v, 12.5, g.tx, true));
        });
    }
}

// ---- Versiones ----
fn versiones(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Versiones", "Elige la versión de Minecraft con la que quieres jugar. Se instala sola al pulsar «Lanzar juego».");
    ui.horizontal(|ui| {
        match a.vsrc {
            "carga" => suave(ui, "Cargando la lista de versiones…"),
            "error" => suave(ui, "No se pudo cargar la lista oficial. Pulsa «Recargar lista»."),
            _ => dato(ui, &format!("{} {} · {}", a.versiones.len(), t("versiones"), t("lista oficial de Mojang")), 12.0, tm().m, false),
        };
        if mini(ui, "Recargar lista", Tipo::Normal) {
            a.pedir_versiones();
        }
    });
    let n = |k: &str| a.versiones.iter().filter(|v| k == "all" || v.1 == k).count();
    let l = TIPOS.map(|(k, s)| (k, format!("{} ({})", t(s), n(k)), true));
    let tf = a.tf.clone();
    if let Some(k) = chips(ui, l, &tf) {
        a.tf = k;
    }
    campo(ui, "vq", &mut a.p.vq, "Buscar versión…", 340.0);
    ui.add_space(6.0);
    let q = a.p.vq.trim().to_lowercase();
    let l: Vec<usize> = a.versiones.iter().enumerate().filter(|(_, v)| (tf == "all" || v.1 == tf) && v.0.to_lowercase().contains(&q)).map(|x| x.0).collect();
    if l.is_empty() && a.vsrc == "mojang" {
        suave(ui, "Sin resultados");
    }
    let mut ir = None;
    virtuales(ui, l.len(), 42.0 * tm().d, 6.0, |ui, k| {
        let v = &a.versiones[l[k]];
        let lds = CARGADORES.iter().filter(|c| a.cargadores.hay(c, &v.0)).copied().collect::<Vec<_>>().join(" · ");
        let tipo = if tf == "all" { TIPOS.iter().find(|x| x.0 == v.1).map_or("", |x| x.1) } else { "" };
        let r = Fila { alto: 42.0 * tm().d, on: v.0 == a.sel.mc, clic: true, lineas: &[(&v.0, 13.5, true)], ..Default::default() }.ver(ui, |_, _| {}, |ui| {
            dato(ui, &lds, 12.0, tm().m, false);
            if !tipo.is_empty() {
                insignia(ui, tipo, tm().m);
            }
        });
        if r.clicked() {
            ir = Some(v.clone());
        }
    });
    if let Some(v) = ir {
        a.elige(&v.0, &v.1, None, "");
        a.ve(Pag::Inicio);
    }
}

// ---- Mods ----
fn buscar(a: &mut App, mas: bool, fresco: bool) {
    let (mc, ld) = (a.sel.mc.clone(), a.sel.ld.clone());
    let m = &mut a.p.mods;
    m.turno += 1;
    m.buscar_en = None;
    if !mas {
        m.l.clear();
        m.total = 0;
    }
    let k = cat::CLASES.iter().position(|x| x.0 == m.clase).unwrap_or(0);
    m.para = m.compat[k].then_some((mc, ld));
    m.info = "Buscando…".into();
    let b = Busca { cf: m.cf, clase: m.clase.clone(), q: m.q.trim().into(), cat: m.cat.clone(), orden: m.orden.clone(), desde: m.l.len(), para: m.para.clone(), fresco };
    let n = m.turno;
    a.tarea(move |c| cat::buscar(c, &b), move |a, r| {
        let m = &mut a.p.mods;
        if m.turno != n {
            return;
        }
        match r {
            Ok((l, tot)) => {
                m.l.extend(l);
                m.total = tot;
                let en = m.para.as_ref().map_or(String::new(), |(mc, ld)| format!(" {} {}{mc}", t("para"), if m.clase == "mod" && ld != "Vanilla" { format!("{ld} ") } else { String::new() }));
                m.info = if m.l.is_empty() { "Sin resultados. Prueba otra categoría o quita el filtro de versión.".into() } else { format!("{} {}{en}", tot, t("resultados")) };
            }
            Err(e) => m.info = format!("{} {}", t("Error de conexión:"), t(&e.msg)),
        }
    });
}
pub fn buscar_mod(a: &mut App, q: &str) {
    a.p.mods = Catalogo { q: q.into(), ..Default::default() };
    a.ve(Pag::Mods);
}
fn mods(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Mods y Modpacks", "Busca mods, modpacks, shaders y texturas. Al instalar eliges la instancia donde van.");
    let mut ya = false;
    let k = a.p.mods.clase.clone();
    if let Some(n) = chips(ui, cat::CLASES.map(|x| (x.0, x.1.to_string(), true)), &k) {
        a.p.mods.clase = n;
        a.p.mods.cat.clear();
        a.p.mods.estado.clear();
        ya = true;
    }
    if let Some(n) = chips(ui, [("mr", "Modrinth".to_string(), true), ("cf", "CurseForge".to_string(), true)], if a.p.mods.cf { "cf" } else { "mr" }) {
        a.p.mods.cf = n == "cf";
        a.p.mods.cat.clear();
        ya = true;
    }
    let mut fresco = false;
    ui.horizontal_wrapped(|ui| {
        let r = campo(ui, "q", &mut a.p.mods.q, "Buscar mods, modpacks, shaders…", 320.0);
        if r.changed() {
            a.p.mods.buscar_en = Some(ui.input(|i| i.time) + 0.35);
        }
        ya |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ya |= selector(ui, "mo", &mut a.p.mods.orden, &cat::ORDENES.map(|x| (x.0.into(), x.1.into())), 150.0);
        if mini(ui, "Recargar", Tipo::Normal) {
            (ya, fresco) = (true, true);
        }
        let i = cat::CLASES.iter().position(|x| x.0 == a.p.mods.clase).unwrap_or(0);
        let on = a.p.mods.compat[i];
        let s = if on { format!("Solo compatibles con {}", a.sel.mc) } else { "Todas las versiones".into() };
        if casilla(ui, &mut a.p.mods.compat[i], &s) {
            ya = true;
        }
    });
    let c = a.p.mods.cat.clone();
    let l = std::iter::once(("", "Todas".to_string(), true)).chain(cat::categorias(&a.p.mods.clase).iter().map(|x| (x.0, x.1.to_string(), true)));
    if a.p.mods.cf {
        // CurseForge no tiene estas categorías
    } else if let Some(n) = chips(ui, l, &c) {
        a.p.mods.cat = n;
        ya = true;
    }
    if let Some(e) = a.p.mods.buscar_en {
        let queda = e - ui.input(|i| i.time);
        if queda <= 0.0 { ya = true } else { ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(queda)) }
    }
    if ya {
        buscar(a, false, fresco);
    }
    let info = a.p.mods.info.clone();
    suave(ui, &info);

    let (w, sep, alto) = (ui.available_width(), 12.0, 206.0);
    let c = ((w + sep) / (250.0 + sep)).floor().max(1.0) as usize;
    let ancho = (w - sep * (c - 1) as f32) / c as f32;
    let n = a.p.mods.l.len();
    let (q, _) = ui.allocate_exact_size(vec2(w, (n.div_ceil(c) as f32 * (alto + sep)).max(0.0)), Sense::hover());
    let mut pulsa = None;
    for i in 0..n {
        let r = Rect::from_min_size(q.min + vec2((i % c) as f32 * (ancho + sep), (i / c) as f32 * (alto + sep)), vec2(ancho, alto));
        if ui.is_rect_visible(r) && ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(&a.p.mods.l[i].id), |ui| ficha(a, ui, r, i)).inner {
            pulsa = Some(a.p.mods.l[i].clone());
        }
    }
    if n > 0 && (n as u64) < a.p.mods.total {
        ui.vertical_centered(|ui| if boton(ui, "Cargar más") {
            buscar(a, true, false);
        });
    }
    if let Some(h) = pulsa {
        let k = a.p.mods.clase.clone();
        if k == "modpack" && !h.web.is_empty() {
            a.orden("open", json!(h.web));
        } else if k == "modpack" { a.abre(ventanas::VersionPack::nueva(h)) } else { a.abre(ventanas::Instalar::nuevo(h, k)) }
    }
}
fn ficha(a: &App, ui: &mut Ui, r: Rect, i: usize) -> bool {
    let (g, h) = (tm(), &a.p.mods.l[i]);
    ui.painter().rect(r, redondeo(16.0), panel(0.0), Stroke::new(1.0, g.l), StrokeKind::Inside);
    let d = r.shrink(14.0);
    let ic = Rect::from_min_size(d.min, vec2(44.0, 44.0));
    if !a.img.pintar(ui.painter(), ic, &h.i, 10.0, Color32::WHITE) {
        inicial(ui.painter(), ic, &h.t, mezcla(g.ac, g.p2, 0.35));
    }
    let linea = |s: &str, tam: f32, c: Color32, neg: bool, w: f32, n: usize| {
        let mut j = rico(s, tam, c, neg);
        j.wrap = egui::text::TextWrapping { max_width: w, max_rows: n, ..Default::default() };
        ui.painter().layout_job(j)
    };
    let x = ic.right() + 10.0;
    ui.painter().galley(pos2(x, d.top() + 2.0), linea(&h.t, 13.5, g.tx, true, d.right() - x, 1), g.tx);
    if !h.a.is_empty() {
        ui.painter().galley(pos2(x, d.top() + 22.0), linea(&format!("{} {}", t("por"), h.a), 11.5, g.m, false, d.right() - x, 1), g.m);
    }
    ui.painter().galley(pos2(d.left(), d.top() + 52.0), linea(&h.d, 12.0, g.m, false, d.width(), 3), g.m);
    let y = d.top() + 114.0;
    icono::pintar(ui.painter(), pos2(d.left() + 6.0, y), 12.0, "dl", g.m);
    let mut px = ui.painter().text(pos2(d.left() + 16.0, y), Align2::LEFT_CENTER, cat::cantidad(h.dl), FontId::proportional(11.5), g.m).right() + 10.0;
    icono::pintar(ui.painter(), pos2(px + 6.0, y), 12.0, "heart", g.m);
    px = ui.painter().text(pos2(px + 16.0, y), Align2::LEFT_CENTER, cat::cantidad(h.fl), FontId::proportional(11.5), g.m).right() + 10.0;
    let resto = if h.ld.is_empty() { format!("MC {}", h.mc) } else { format!("MC {} · {}", h.mc, h.ld) };
    let l = linea(&resto, 11.5, g.m, false, (d.right() - px).max(10.0), 1);
    ui.painter().galley(pos2(px, y - l.size().y / 2.0), l, g.m);
    let ct = h.c.iter().map(|c| t(c)).collect::<Vec<_>>().join(" · ");
    ui.painter().galley(pos2(d.left(), y + 9.0), linea(&ct, 11.0, g.ac, false, d.width(), 1), g.m);
    let e = a.p.mods.estado.get(&h.id);
    let normal = if a.p.mods.clase == "modpack" { if a.p.mods.cf { "Abrir en CurseForge" } else { "Crear instancia" } } else { "Instalar" };
    let b = Rect::from_min_max(pos2(d.left(), d.bottom() - 30.0), d.max);
    let libre = e.is_none_or(|e| e.contains('✓'));
    ui.scope_builder(UiBuilder::new().max_rect(b), |ui| si(ui, libre, |ui| mini(ui, e.map_or(normal, |e| e), Tipo::Normal))).inner
}

// ---- Instancias ----
fn instancias(a: &mut App, ui: &mut Ui) {
    let g = tm();
    titulo(ui, "Instancias", "Se crean solas al jugar una versión. Cada una tiene sus propios mundos y mods.");
    ui.horizontal_wrapped(|ui| {
        if principal(ui, "Crear instancia") {
            let m = ventanas::Crear::nueva(a);
            a.abre(m);
        }
        if boton(ui, "Otros launchers") {
            let m = ventanas::Importar::nuevo(a);
            a.abre(m);
        }
        if boton(ui, "Añadir modpack") {
            a.abre(mas_ventanas::Anadir::default());
        }
        if boton(ui, "Capturas") {
            let m = mas_ventanas::Capturas::nueva(a, "all");
            a.abre(m);
        }
        if boton(ui, "Importar") {
            a.pide("inst:import", Value::Null, |a, r| match r {
                Ok(r) if r["canceled"] != true => {
                    a.leer_instancias();
                    let n = r["failed"].as_array().map_or(0, Vec::len);
                    let s = format!("{} {}", t("Instancia importada:"), r["ins"]["name"].as_str().unwrap_or(""));
                    a.flash(if n > 0 { format!("{s} ({})", t(&format!("faltan {n} archivos"))) } else { s });
                }
                Err(e) => a.flash(format!("{} {}", t("No se pudo importar:"), t(&e.msg))),
                _ => {}
            });
        }
        if boton(ui, "Abrir carpeta") {
            a.orden("folder", Value::Null);
        }
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        campo(ui, "iq", &mut a.p.iq, "Buscar instancia…", 260.0);
        let o = a.cfg["instSort"].as_str().unwrap_or("last").to_string();
        if let Some(k) = chips(ui, [("last", "Último uso"), ("name", "Nombre"), ("time", "Tiempo jugado")].map(|x| (x.0, x.1.to_string(), true)), &o) {
            a.guarda(json!({"instSort": k}));
        }
    });
    let et = |i: &Value| i["tags"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
    let mut tags: Vec<String> = a.inst.iter().flat_map(et).collect::<HashSet<_>>().into_iter().collect();
    tags.sort();
    if !tags.contains(&a.p.etiqueta) {
        a.p.etiqueta.clear();
    }
    if !tags.is_empty() {
        let on = a.p.etiqueta.clone();
        if let Some(k) = chips(ui, std::iter::once(("", "Todas".to_string(), true)).chain(tags.iter().map(|x| (x.as_str(), x.clone(), true))), &on) {
            a.p.etiqueta = k;
        }
    }
    if a.inst.is_empty() {
        suave(ui, "Todavía no tienes instancias. Elige una versión y pulsa Lanzar juego, o importa un modpack.");
        return;
    }
    let q = a.p.iq.trim().to_lowercase();
    let s = |i: &Value, k: &str| i[k].as_str().unwrap_or("").to_string();
    let mut l: Vec<&Value> = a.inst.iter().filter(|i| {
        let et = et(i);
        (a.p.etiqueta.is_empty() || et.contains(&a.p.etiqueta)) && (q.is_empty() || [s(i, "name"), s(i, "note"), et.join(" "), s(i, "mc"), s(i, "ld")].join(" ").to_lowercase().contains(&q))
    }).collect();
    let orden = a.cfg["instSort"].as_str().unwrap_or("last");
    l.sort_by(|x, y| {
        let n = |i: &Value, k: &str| i[k].as_u64().unwrap_or(0);
        let f = (y["fav"] == true).cmp(&(x["fav"] == true));
        let o = match orden { "last" => n(y, "lastPlayed").cmp(&n(x, "lastPlayed")), "time" => n(y, "playMs").cmp(&n(x, "playMs")), _ => std::cmp::Ordering::Equal };
        f.then(o).then_with(|| s(x, "name").to_lowercase().cmp(&s(y, "name").to_lowercase()))
    });
    if l.is_empty() {
        suave(ui, "Ninguna instancia coincide.");
        return;
    }
    let favs = l.iter().filter(|i| i["fav"] == true).count();
    let mut que: Option<(&str, Value)> = None;
    for (k, i) in l.iter().enumerate() {
        if favs > 0 && (k == 0 || k == favs) {
            etiqueta(ui, if k == 0 { "Favoritas" } else { "Otras instancias" });
        }
        let (ic, c) = icono_inst(i);
        let ram = i["ram"].as_u64().unwrap_or(0);
        let et = et(i);
        let n = if et.is_empty() { s(i, "name") } else { format!("{}   #{}", s(i, "name"), et.join(" #")) };
        let d = format!("{} · {}{} · {}", s(i, "ld"), s(i, "mc"), if ram > 0 { format!(" · {ram} GB") } else { String::new() }, linea_juego(i));
        let nota = s(i, "note").replace('\n', " ");
        let alto = if nota.is_empty() { 66.0 } else { 82.0 } * tm().d.max(0.9);
        let fav = i["fav"] == true;
        let r = ui.push_id(s(i, "id"), |ui| Fila { alto, clic: true, lado: 44.0, lineas: &[(&n, 14.0, true), (&d, 12.0, false), (&nota, 12.0, false)], ..Default::default() }.ver(ui, |ui, q| cuadro_en(ui, q, ic, c), |ui| {
            if mini(ui, "Borrar", Tipo::Peligro) {
                que = Some(("del", (*i).clone()));
            }
            if mini(ui, "Opciones", Tipo::Normal) {
                que = Some(("opt", (*i).clone()));
            }
            if mini(ui, "Detalles y mods", Tipo::Normal) {
                que = Some(("mods", (*i).clone()));
            }
            if si(ui, !a.jugando, |ui| mini(ui, "Jugar", Tipo::Principal)) {
                que = Some(("play", (*i).clone()));
            }
            let (q, r) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
            let ay = t(if fav { "Quitar de favoritas" } else { "Fijar arriba como favorita" });
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, fav, &ay));
            ui.painter().text(q.center(), Align2::CENTER_CENTER, if fav { "★" } else { "☆" }, FontId::proportional(18.0), if fav { AMARILLO } else if r.hovered() { g.tx } else { g.m });
            if r.on_hover_text(ay).clicked() {
                que = Some(("fav", (*i).clone()));
            }
        })).inner;
        if r.clicked() && que.is_none() {
            que = Some(("mods", (*i).clone()));
        }
    }
    let Some((k, i)) = que else { return };
    let id = i["id"].as_str().unwrap_or("").to_string();
    match k {
        "fav" => {
            if let Err(e) = a.ya("inst:update", json!({"id": id, "patch": {"fav": i["fav"] != true}})) {
                a.flash(e.msg);
            }
            a.leer_instancias();
        }
        "play" => {
            a.elige_inst(&i);
            a.ve(Pag::Inicio);
            a.lanzar(&id, "");
        }
        "opt" => a.opciones_de(&id),
        "del" => borrar(a, &i),
        _ => a.mods_de(&id),
    }
}
pub fn borrar(a: &mut App, i: &Value) {
    let id = i["id"].as_str().unwrap_or("").to_string();
    a.pregunta(format!("¿Borrar «{}» con sus mundos y mods? No se puede deshacer.", i["name"].as_str().unwrap_or("")), move |a| {
        a.pide("inst:del", json!(id), |a, r| {
            a.leer_instancias();
            match r {
                Ok(_) => {
                    a.cierra();
                    a.flash("Instancia borrada");
                }
                Err(e) => a.flash(e.msg),
            }
        });
    });
}

// ---- Consola ----
fn consola(a: &mut App, ui: &mut Ui) {
    let g = tm();
    ui.horizontal_top(|ui| {
        let w = ui.available_width() - 300.0;
        ui.allocate_ui_with_layout(vec2(w, 50.0), Layout::top_down(Align::Min), |ui| titulo(ui, "Consola", "Lo que escribe Minecraft mientras juegas. Errores en rojo, avisos en amarillo."));
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if boton(ui, "Limpiar") {
                a.consola.clear();
                a.p.consola.cambio();
            }
            let guardar = boton(ui, "Guardar…");
            let copiar = boton(ui, "Copiar");
            if guardar || copiar {
                let s: Vec<&str> = filtradas(a).into_iter().map(|i| a.consola[i as usize].t.as_str()).collect();
                if s.is_empty() {
                    a.flash(if copiar { "No hay nada que copiar" } else { "No hay nada que guardar" });
                } else if copiar {
                    let s = s.join("\n");
                    copiar_texto(a, s, "Consola copiada ✓");
                } else {
                    let s = s.join("\n");
                    a.pide("text:save", json!({"name": "consola-nova.txt", "text": s}), |a, r| match r {
                        Ok(r) if r["canceled"] != true => a.flash("Consola guardada ✓"),
                        Err(e) => a.flash(e.msg),
                        _ => {}
                    });
                }
            }
        });
    });
    if a.p.consola.vis.is_none() {
        let v = filtradas(a);
        let n = |k: char| a.consola.iter().filter(|l| l.n == k).count();
        a.p.consola.n = (n('e'), n('w'));
        a.p.consola.vis = Some(v);
    }
    ui.horizontal_wrapped(|ui| {
        if campo(ui, "cq", &mut a.p.consola.q, "Buscar en la consola…", 260.0).changed() {
            a.p.consola.cambio();
        }
        let (e, w) = a.p.consola.n;
        let on = a.p.consola.nivel.clone();
        if let Some(k) = chips(ui, [("all", t("Todo"), true), ("e", format!("{} ({e})", t("Errores")), true), ("w", format!("{} ({w})", t("Avisos")), true), ("i", t("Info"), true)], &on) {
            a.p.consola.nivel = k;
            a.p.consola.cambio();
        }
        casilla(ui, &mut a.p.consola.seguir, "Seguir al final");
    });
    let q = ui.available_rect_before_wrap();
    ui.painter().rect(q, redondeo(14.0), Color32::from_rgb(6, 8, 12), Stroke::new(1.0, g.l), StrokeKind::Inside);
    let v = a.p.consola.vis.as_deref().unwrap_or(&[]);
    if v.is_empty() {
        let s = t(if a.consola.is_empty() { "Aún no hay salida. Lanza el juego y aparecerá aquí." } else { "Ninguna línea coincide con el filtro." });
        ui.painter().text(q.center(), Align2::CENTER_CENTER, s, FontId::proportional(13.0), g.m);
        return;
    }
    let f = FontId::monospace(12.0);
    let alto = 17.0;
    let busca = a.p.consola.q.trim().to_lowercase();
    ui.scope_builder(UiBuilder::new().max_rect(q.shrink(10.0)), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let s = ScrollArea::both().id_salt("cov").auto_shrink(false).stick_to_bottom(a.p.consola.seguir).show_rows(ui, alto, v.len(), |ui, r| {
            for i in r {
                let Some(l) = a.consola.get(v[i] as usize) else { continue };
                let c = match l.n { 'e' => Color32::from_rgb(0xff, 0x8a, 0x94), 'w' => AMARILLO, 's' => g.ac, 'd' => Color32::from_rgb(0x6b, 0x72, 0x86), _ => Color32::from_rgb(0xc3, 0xca, 0xd9) };
                let gl = ui.painter().layout_no_wrap(l.t.clone(), f.clone(), c);
                let (p, _) = ui.allocate_exact_size(vec2(gl.size().x, alto), Sense::hover());
                // lo buscado se resalta: la letra es de ancho fijo
                if let Some(x) = (!busca.is_empty()).then(|| l.t.to_lowercase().find(&busca)).flatten() {
                    let car = gl.size().x / l.t.chars().count().max(1) as f32;
                    let n = l.t.to_lowercase()[..x].chars().count() as f32;
                    ui.painter().rect_filled(Rect::from_min_size(p.min + vec2(n * car, 1.0), vec2(busca.chars().count() as f32 * car, alto - 2.0)), 2.0, AMARILLO.gamma_multiply(0.35));
                }
                ui.painter().galley(p.min, gl, c);
            }
        });
        let abajo = s.state.clamped_offset().y + s.inner_rect.height() >= s.content_size.y - 40.0;
        if ui.input(|i| i.smooth_scroll_delta().y != 0.0 || i.pointer.any_down()) {
            a.p.consola.seguir = abajo;
        }
    });
}
fn filtradas(a: &App) -> Vec<u32> {
    let c = &a.p.consola;
    let q = c.q.trim().to_lowercase();
    a.consola.iter().enumerate().filter(|(_, l)| (c.nivel == "all" || c.nivel.starts_with(l.n)) && (q.is_empty() || l.t.to_lowercase().contains(&q))).map(|x| x.0 as u32).collect()
}
pub fn copiar_texto(a: &mut App, s: String, ok: &'static str) {
    a.pide("clip:text", json!(s), move |a, r| a.flash(if r.is_ok() { ok } else { "No se pudo copiar" }));
}

// ---- Redes ----
const REDES: [(&str, &str, u32, &str); 5] = [
    ("TikTok", "b-tiktok", 0x25F4EE, "https://www.tiktok.com/@justmarcodev"),
    ("Twitch", "b-twitch", 0x9146FF, "https://www.twitch.tv/justmarcodrt"),
    ("Instagram", "b-instagram", 0xE4405F, "https://www.instagram.com/justmarcodev/"),
    ("GitHub", "b-github", 0xC9D1D9, "https://github.com/JustMarcoDev"),
    ("Web", "globe", 0x4FA8FF, "https://justmarcodev.github.io/nova-launcher-web/"),
];
fn redes(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Redes", "Dónde encontrar a Nova Launcher y a su creador.");
    tarjeta(ui, |ui| ui.horizontal(|ui| {
        let (q, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
        icono::logo(ui.painter(), q.center(), 60.0, tm().ac);
        ui.vertical(|ui| {
            texto(ui, "Creador de Nova Launcher", 18.0, tm().tx, true);
            suave(ui, "Sigue al creador para ver novedades, avances y próximas versiones.");
        });
    }));
    ui.add_space(6.0);
    for (n, ic, c, u) in REDES {
        let c = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
        let r = Fila { alto: 64.0, clic: true, lado: 42.0, lineas: &[(n, 14.0, true), (u.trim_start_matches("https://").trim_start_matches("www."), 12.0, false)], ..Default::default() }.ver(ui, |ui, q| cuadro_en(ui, q, ic, c), |ui| drop(suave(ui, "Abrir")));
        if r.clicked() {
            a.enlace(u);
        }
    }
}

// ---- Ayuda ----
fn llano(s: &str) -> String {
    s.to_lowercase().chars().map(|c| match c { 'á' | 'à' | 'ä' | 'â' | 'ã' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'ï' | 'î' => 'i', 'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o', 'ú' | 'ù' | 'ü' | 'û' => 'u', 'ñ' => 'n', 'ç' => 'c', c => c }).collect()
}
fn ayuda(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Ayuda", "Los problemas más típicos, con su causa y los pasos para arreglarlos.");
    campo(ui, "ayq", &mut a.p.ayuda.q, "Buscar un problema: Java, RAM, antivirus…", 420.0);
    ui.add_space(6.0);
    let d = a.ya("ayuda:get", Value::Null).unwrap_or_default();
    let q = llano(&a.p.ayuda.q);
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut n = 0;
    for x in d["items"].as_array().into_iter().flatten() {
        let pasos: Vec<String> = x["pasos"].as_array().into_iter().flatten().map(|p| t(&s(p))).collect();
        if !q.is_empty() {
            let h = llano(&[s(&x["t"]), t(&s(&x["t"])), t(&s(&x["causa"])), pasos.join(" "), x["q"].as_array().into_iter().flatten().map(&s).collect::<Vec<_>>().join(" ")].join(" "));
            if !q.split_whitespace().all(|w| h.contains(w)) {
                continue;
            }
        }
        n += 1;
        let id = s(&x["id"]);
        let on = a.p.ayuda.abierta == id;
        let ic = s(&x["ic"]);
        let r = ui.push_id(&id, |ui| Fila { alto: 54.0, on, clic: true, lado: 32.0, lineas: &[(&t(&s(&x["t"])), 13.5, true)], ..Default::default() }
            .ver(ui, |ui, q| cuadro_en(ui, q, &ic, tm().ac), |ui| { let (q, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover()); icono::pintar(ui.painter(), q.center(), 16.0, if on { "x" } else { "down" }, tm().m); })).inner;
        if on && std::mem::take(&mut a.p.ayuda.ir) {
            r.scroll_to_me(Some(Align::Min));
        }
        if r.clicked() {
            a.p.ayuda.abierta = if on { String::new() } else { id };
        }
        if on {
            tarjeta(ui, |ui| {
                etiqueta(ui, "Causa");
                normal(ui, &s(&x["causa"]));
                etiqueta(ui, "Qué hacer");
                for (k, p) in pasos.iter().enumerate() {
                    dato(ui, &format!("{}. {p}", k + 1), 13.0, tm().tx, false);
                }
                ui.horizontal_wrapped(|ui| for g in x["ir"].as_array().into_iter().flatten() {
                    if mini(ui, &s(&g["l"]), Tipo::Normal) {
                        match g["k"].as_str().unwrap_or("") {
                            "diag" => { let m = ventanas::Diagnostico::nuevo(a, ""); a.abre(m) }
                            "set" => a.ve(Pag::Ajustes),
                            "inst" => a.ve(Pag::Instancias),
                            "con" => a.ve(Pag::Consola),
                            "mods" => a.ve(Pag::Mods),
                            _ => {}
                        }
                    }
                });
            });
        }
    }
    if n == 0 {
        suave(ui, "No hay ningún problema que coincida. Prueba con otras palabras o abre el Diagnóstico.");
    }
}
