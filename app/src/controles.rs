//! Tema y controles: los colores y formas del Nova Launcher original, pintados con egui.
use crate::{icono, idioma::t};
use egui::text::{LayoutJob, TextFormat};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Label, Margin, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, Role};
use serde_json::Value;
use std::cell::Cell;

#[derive(Clone, Copy)]
pub struct Tema {
    pub ac: Color32,
    pub bg: Color32,
    pub p: Color32,
    pub p2: Color32,
    pub l: Color32,
    pub tx: Color32,
    pub m: Color32,
    /// Redondeo, densidad y opacidad de los paneles (1 = normal).
    pub rs: f32,
    pub d: f32,
    pub pa: f32,
    pub lsp: f32,
    pub wsp: f32,
    pub lh: f32,
    pub grande: bool,
}
const fn rgb(x: u32) -> Color32 {
    Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}
pub const ROJO: Color32 = rgb(0xff6b7a);
pub const AMARILLO: Color32 = rgb(0xfacc15);
pub const TINTA: Color32 = rgb(0x04140a);
thread_local!(static TEMA: Cell<Tema> = const { Cell::new(Tema { ac: rgb(0x2ee06f), bg: rgb(0x080a0f), p: rgb(0x0f1219), p2: rgb(0x151923), l: rgb(0x20232b), tx: rgb(0xeef1f8), m: rgb(0x8a92a6), rs: 1.0, d: 1.0, pa: 0.6, lsp: 0.0, wsp: 0.0, lh: 1.45, grande: false }) });
pub fn tm() -> Tema {
    TEMA.get()
}
pub fn color(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6)?;
    u32::from_str_radix(h, 16).ok().map(rgb)
}
/// `k` partes de `a` y el resto de `b`.
pub fn mezcla(a: Color32, b: Color32, k: f32) -> Color32 {
    b.lerp_to_gamma(a, k)
}
pub fn redondeo(px: f32) -> CornerRadius {
    CornerRadius::same((px * tm().rs).clamp(0.0, 120.0) as u8)
}

pub const TEMAS: [(&str, &str, [u32; 3]); 8] = [
    ("oscuro", "Oscuro", [0x080a0f, 0x0f1219, 0x151923]),
    ("negro", "Negro", [0x000000, 0x07080b, 0x0d0f14]),
    ("carbon", "Carbón", [0x0e0f12, 0x16181d, 0x1e2128]),
    ("medianoche", "Medianoche", [0x060a18, 0x0c1226, 0x131b36]),
    ("oceano", "Océano", [0x04121a, 0x081c28, 0x0e2736]),
    ("bosque", "Bosque", [0x06120b, 0x0b1c12, 0x112a1b]),
    ("violeta", "Violeta", [0x0b0613, 0x140c22, 0x1c1131]),
    ("vino", "Vino", [0x140609, 0x200c12, 0x2e121b]),
];

pub fn aplicar(ctx: &egui::Context, cfg: &Value) {
    let n = |k: &str, d: f64| cfg[k].as_f64().unwrap_or(d) as f32;
    let c = TEMAS.iter().find(|x| cfg["theme"] == x.0).unwrap_or(&TEMAS[0]).2;
    let (con, dis, sol) = (cfg["contrast"] == true, cfg["dys"] == true, cfg["solid"] == true);
    let tema = Tema {
        ac: cfg["accent"].as_str().and_then(color).unwrap_or(rgb(0x2ee06f)),
        bg: rgb(c[0]),
        p: rgb(c[1]),
        p2: rgb(c[2]),
        l: Color32::from_white_alpha(if con { 90 } else { 18 }),
        tx: if con { Color32::WHITE } else { rgb(0xeef1f8) },
        m: if con { rgb(0xc9d0e0) } else { rgb(0x8a92a6) },
        rs: n("radius", 100.0) / 100.0,
        d: match cfg["density"].as_str() { Some("compacta") => 0.78, Some("comoda") => 1.25, _ => 1.0 },
        pa: if sol { 1.0 } else { n("panelAlpha", 60.0) / 100.0 },
        lsp: n("lsp", 0.0) + if dis { 0.6 } else { 0.0 },
        wsp: n("wsp", 0.0) + if dis { 3.0 } else { 0.0 },
        lh: n("lh", 145.0) / 100.0 + if dis { 0.15 } else { 0.0 },
        grande: cfg["bigTargets"] == true,
    };
    TEMA.set(tema);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        let v = &mut s.visuals;
        v.override_text_color = Some(tema.tx);
        v.window_fill = rgb(0x121620);
        v.panel_fill = Color32::TRANSPARENT;
        v.text_edit_bg_color = Some(tema.p2);
        v.extreme_bg_color = tema.p2;
        v.window_stroke = Stroke::new(1.0, mezcla(tema.ac, tema.p2, 0.32));
        v.menu_corner_radius = redondeo(12.0);
        v.selection.bg_fill = mezcla(tema.ac, tema.p2, 0.45);
        v.selection.stroke = Stroke::new(1.0, tema.ac);
        v.slider_trailing_fill = true;
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        v.weak_text_color = Some(tema.m);
        v.popup_shadow = egui::Shadow::NONE;
        for (w, b) in [(&mut v.widgets.noninteractive, tema.l), (&mut v.widgets.inactive, tema.l), (&mut v.widgets.hovered, tema.ac), (&mut v.widgets.active, tema.ac), (&mut v.widgets.open, tema.ac)] {
            w.bg_fill = tema.p2;
            w.weak_bg_fill = tema.p2;
            w.bg_stroke = Stroke::new(1.0, b);
            w.fg_stroke = Stroke::new(1.4, tema.tx);
            w.corner_radius = redondeo(10.0);
            w.expansion = 0.0;
        }
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
            w.fg_stroke = Stroke::new(1.4, tema.ac);
        }
        v.widgets.inactive.bg_fill = mezcla(tema.ac, rgb(0x2b3245), 0.3);
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 7.0);
        s.spacing.slider_rail_height = 6.0;
        s.spacing.interact_size.y = if tema.grande { 38.0 } else { 30.0 };
        s.spacing.scroll = egui::style::ScrollStyle { bar_width: 7.0, ..egui::style::ScrollStyle::solid() };
        s.spacing.scroll.bar_inner_margin = 6.0;
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.4;
        s.animation_time = if cfg["rmotion"] == true { 0.0 } else { 0.1 };
        let f = |t: f32| FontId::new(t, FontFamily::Proportional);
        s.text_styles = [(egui::TextStyle::Small, f(11.5)), (egui::TextStyle::Body, f(13.0)), (egui::TextStyle::Button, f(13.0)), (egui::TextStyle::Heading, f(22.0)), (egui::TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace))].into();
    });
}

pub fn negrita() -> FontFamily {
    FontFamily::Name("negrita".into())
}
/// Texto ya traducido, con el espaciado elegido en Accesibilidad.
pub fn rico(s: &str, tam: f32, c: Color32, neg: bool) -> LayoutJob {
    let g = tm();
    let f = TextFormat {
        font_id: FontId::new(tam, if neg { negrita() } else { FontFamily::Proportional }),
        color: c,
        extra_letter_spacing: g.lsp,
        line_height: Some((tam * g.lh).round()),
        valign: Align::Center,
        ..Default::default()
    };
    if g.wsp <= 0.0 {
        return LayoutJob::single_section(s.into(), f);
    }
    let mut j = LayoutJob::default();
    let hueco = TextFormat { extra_letter_spacing: g.lsp + g.wsp, ..f.clone() };
    for (i, p) in s.split(' ').enumerate() {
        if i > 0 {
            j.append(" ", 0.0, hueco.clone());
        }
        j.append(p, 0.0, f.clone());
    }
    j
}
/// Datos tal cual (nombres, rutas): no se traducen.
pub fn dato(ui: &mut Ui, s: &str, tam: f32, c: Color32, neg: bool) -> Response {
    ui.add(Label::new(rico(s, tam, c, neg)).wrap())
}
pub fn corto(ui: &mut Ui, s: &str, tam: f32, c: Color32, neg: bool) -> Response {
    ui.add(Label::new(rico(s, tam, c, neg)).truncate())
}
pub fn texto(ui: &mut Ui, s: &str, tam: f32, c: Color32, neg: bool) -> Response {
    dato(ui, &t(s), tam, c, neg)
}
pub fn normal(ui: &mut Ui, s: &str) -> Response {
    texto(ui, s, 13.0, tm().tx, false)
}
pub fn suave(ui: &mut Ui, s: &str) -> Response {
    texto(ui, s, 12.0, tm().m, false)
}
pub fn etiqueta(ui: &mut Ui, s: &str) -> Response {
    dato(ui, &t(s).to_uppercase(), 11.0, tm().m, false)
}
pub fn titulo(ui: &mut Ui, s: &str, sub: &str) {
    texto(ui, s, 22.0, tm().tx, true);
    if !sub.is_empty() {
        suave(ui, sub);
    }
    ui.add_space(8.0);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tipo {
    Normal,
    Principal,
    Peligro,
}
fn foco(ui: &Ui, r: &Response, q: Rect, radio: CornerRadius) {
    if r.has_focus() {
        ui.painter().rect_stroke(q.expand(2.0), radio, Stroke::new(1.5, tm().tx), StrokeKind::Outside);
    }
}
fn boton_de(ui: &mut Ui, s: &str, ti: Tipo, peq: bool) -> Response {
    let g = tm();
    let (tam, pad) = if peq { (12.0, vec2(12.0, 5.0)) } else { (13.0, vec2(16.0, 8.0)) };
    let pad = if g.grande { pad + vec2(4.0, 5.0) } else { pad };
    let txt = t(s);
    let c = match ti { Tipo::Principal => TINTA, Tipo::Peligro => ROJO, _ => g.tx };
    let mut j = rico(&txt, tam, c, true);
    j.wrap.max_rows = 1;
    j.wrap.max_width = (ui.available_width() - 2.0 * pad.x).max(40.0);
    let gal = ui.painter().layout_job(j);
    let (q, r) = ui.allocate_exact_size(gal.size() + 2.0 * pad, Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &txt));
    if ui.is_rect_visible(q) {
        let h = r.hovered() || r.has_focus();
        let (f, b) = match ti {
            Tipo::Principal => (if h { mezcla(Color32::WHITE, g.ac, 0.15) } else { g.ac }, g.ac),
            Tipo::Peligro => (g.p2, if h { ROJO } else { mezcla(ROJO, g.p2, 0.3) }),
            _ => (g.p2, if h { g.ac } else { g.l }),
        };
        ui.painter().rect(q, redondeo(10.0), f, Stroke::new(1.0, b), StrokeKind::Inside);
        ui.painter().galley(q.min + pad, gal, c);
        foco(ui, &r, q, redondeo(10.0));
    }
    r
}
pub fn boton(ui: &mut Ui, s: &str) -> bool {
    boton_de(ui, s, Tipo::Normal, false).clicked()
}
pub fn principal(ui: &mut Ui, s: &str) -> bool {
    boton_de(ui, s, Tipo::Principal, false).clicked()
}
pub fn mini(ui: &mut Ui, s: &str, ti: Tipo) -> bool {
    boton_de(ui, s, ti, true).clicked()
}
pub fn mini_r(ui: &mut Ui, s: &str, ti: Tipo) -> Response {
    boton_de(ui, s, ti, true)
}
/// Botón que se apaga mientras su tarea está en marcha.
pub fn si(ui: &mut Ui, vale: bool, f: impl FnOnce(&mut Ui) -> bool) -> bool {
    ui.add_enabled_ui(vale, f).inner
}
pub fn boton_icono(ui: &mut Ui, ic: &str, lado: f32, c: Color32, ayuda: &str) -> Response {
    let a = t(ayuda);
    let (q, r) = ui.allocate_exact_size(Vec2::splat(lado), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &a));
    if r.hovered() {
        ui.painter().rect_filled(q, redondeo(lado * 0.28), tm().p2);
    }
    icono::pintar(ui.painter(), q.center(), lado * 0.5, ic, if r.hovered() { tm().tx } else { c });
    foco(ui, &r, q, redondeo(lado * 0.28));
    if a.is_empty() { r } else { r.on_hover_text(a) }
}

/// Opciones en forma de pastilla. Devuelve la que se pulsa.
pub fn chips<'a>(ui: &mut Ui, l: impl IntoIterator<Item = (&'a str, String, bool)>, on: &str) -> Option<String> {
    let g = tm();
    let mut o = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        for (k, n, vale) in l {
            let a = k == on;
            let n = t(&n);
            let gal = ui.painter().layout_job(rico(&n, 13.0, if a { TINTA } else if vale { g.m } else { g.m.gamma_multiply(0.4) }, a));
            let pad = if g.grande { vec2(16.0, 9.0) } else { vec2(13.0, 5.0) };
            let (q, r) = ui.allocate_exact_size(gal.size() + 2.0 * pad, if vale || a { Sense::click() } else { Sense::hover() });
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, vale, a, &n));
            let h = r.hovered() && !a && vale;
            ui.painter().rect(q, redondeo(q.height() / 2.0), if a { g.ac } else { g.p2 }, Stroke::new(1.0, if a || h { g.ac } else { g.l }), StrokeKind::Inside);
            ui.painter().galley(q.min + pad, gal, g.m);
            foco(ui, &r, q, redondeo(q.height() / 2.0));
            if r.clicked() && !a {
                o = Some(k.to_string());
            }
        }
    });
    o
}
pub fn interruptor(ui: &mut Ui, v: &mut bool, nombre: &str) -> bool {
    let g = tm();
    let (q, mut r) = ui.allocate_exact_size(vec2(46.0, 26.0), Sense::click());
    if r.clicked() {
        *v = !*v;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *v, t(nombre)));
    let k = ui.ctx().animate_bool(r.id, *v);
    ui.painter().rect(q, redondeo(13.0), mezcla(g.ac, g.p2, k), Stroke::new(1.0, mezcla(g.ac, mezcla(g.m, g.p2, 0.3), k)), StrokeKind::Inside);
    ui.painter().circle_filled(pos2(q.left() + 13.0 + 20.0 * k, q.center().y), 9.0, Color32::WHITE);
    foco(ui, &r, q, redondeo(13.0));
    r.changed()
}
pub fn casilla(ui: &mut Ui, v: &mut bool, s: &str) -> bool {
    casilla_dato(ui, v, &t(s))
}
pub fn casilla_dato(ui: &mut Ui, v: &mut bool, s: &str) -> bool {
    let g = tm();
    let gal = ui.painter().layout_job({ let mut j = rico(s, 13.0, g.tx, false); j.wrap.max_width = (ui.available_width() - 26.0).max(60.0); j });
    let (q, r) = ui.allocate_exact_size(vec2(26.0 + gal.size().x, gal.size().y.max(20.0)), Sense::click());
    if r.clicked() {
        *v = !*v;
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *v, s));
    let c = Rect::from_min_size(pos2(q.left(), q.top() + 2.0), Vec2::splat(16.0));
    ui.painter().rect(c, 4.0, if *v { g.ac } else { g.p2 }, Stroke::new(1.0, if *v || r.hovered() { g.ac } else { mezcla(g.m, g.p2, 0.5) }), StrokeKind::Inside);
    if *v {
        ui.painter().line(vec![c.min + vec2(3.5, 8.5), c.min + vec2(6.8, 11.5), c.min + vec2(12.5, 4.8)], Stroke::new(2.0, TINTA));
    }
    ui.painter().galley(q.min + vec2(26.0, 0.0), gal, g.tx);
    foco(ui, &r, q, redondeo(4.0));
    r.clicked()
}
/// Devuelve (se está moviendo, se ha soltado): los ajustes solo se guardan al soltar.
pub fn deslizador(ui: &mut Ui, v: &mut f64, min: f64, max: f64, paso: f64, ancho: f32, nombre: &str) -> (bool, bool) {
    ui.spacing_mut().slider_width = ancho;
    // lo recorrido, en el color vivo; lo que falta, apagado
    let antes = std::mem::replace(&mut ui.visuals_mut().selection.bg_fill, tm().ac);
    let r = ui.add(egui::Slider::new(v, min..=max.max(min)).step_by(paso).show_value(false));
    ui.visuals_mut().selection.bg_fill = antes;
    r.widget_info(|| WidgetInfo::slider(true, *v, t(nombre)));
    (r.changed(), r.drag_stopped() || (r.changed() && !r.dragged()))
}
pub fn campo(ui: &mut Ui, id: &str, v: &mut String, pista: &str, ancho: f32) -> Response {
    campo_de(ui, id, v, pista, ancho, 200, false)
}
pub fn campo_de(ui: &mut Ui, id: &str, v: &mut String, pista: &str, ancho: f32, max: usize, secreto: bool) -> Response {
    let p = t(pista);
    let r = ui.add(
        egui::TextEdit::singleline(v).id_salt(id).hint_text(egui::RichText::new(&p).color(tm().m)).desired_width(ancho).char_limit(max).password(secreto)
            .margin(Margin::symmetric(12, if tm().grande { 12 } else { 8 })).background_color(tm().p2),
    );
    ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(p));
    r
}
pub fn parrafo(ui: &mut Ui, id: &str, v: &mut String, pista: &str) -> Response {
    ui.add(egui::TextEdit::multiline(v).id_salt(id).hint_text(egui::RichText::new(t(pista)).color(tm().m)).desired_rows(2).desired_width(f32::INFINITY).char_limit(600).margin(Margin::symmetric(12, 8)).background_color(tm().p2))
}
pub fn selector(ui: &mut Ui, id: &str, v: &mut String, l: &[(String, String)], ancho: f32) -> bool {
    let antes = v.clone();
    let act = l.iter().find(|x| x.0 == *v).map_or_else(|| v.clone(), |x| t(&x.1));
    egui::ComboBox::from_id_salt(id).selected_text(rico(&act, 13.0, tm().tx, false)).width(ancho).height(280.0).truncate().show_ui(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (k, n) in l {
            let r = ui.selectable_label(*k == *v, rico(&t(n), 13.0, tm().tx, false));
            if r.clicked() {
                *v = k.clone();
            }
        }
    });
    antes != *v
}

pub fn panel(alfa: f32) -> Color32 {
    let g = tm();
    // sin el desenfoque de la web, lo de detrás distrae más: se tapa un poco más
    g.p.gamma_multiply((1.0 - (1.0 - g.pa) * 0.5 + alfa).min(1.0))
}
pub fn tarjeta<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    Frame::new().fill(panel(0.0)).stroke(Stroke::new(1.0, tm().l)).corner_radius(redondeo(16.0)).inner_margin(16.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui)
    })
}
pub fn fila<R>(ui: &mut Ui, borde: Color32, f: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    Frame::new().fill(panel(0.14)).stroke(Stroke::new(1.0, borde)).corner_radius(redondeo(14.0)).inner_margin(Margin::symmetric(14, (10.0 * tm().d) as i8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        f(ui)
    })
}
pub fn aviso(ui: &mut Ui, c: Color32, s: &str) {
    Frame::new().fill(c.gamma_multiply(0.12)).stroke(Stroke::new(1.0, c.gamma_multiply(0.35))).corner_radius(redondeo(10.0)).inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        texto(ui, s, 13.0, tm().tx, false);
    });
}
pub fn insignia(ui: &mut Ui, s: &str, c: Color32) {
    let g = ui.painter().layout_job(rico(&t(s), 10.5, c, true));
    let (q, _) = ui.allocate_exact_size(g.size() + vec2(18.0, 8.0), Sense::hover());
    ui.painter().rect_filled(q, redondeo(q.height() / 2.0), c.gamma_multiply(0.16));
    ui.painter().galley(q.min + vec2(9.0, 4.0), g, c);
}
/// Cuadro con icono de las filas y ventanas.
pub fn cuadro(ui: &mut Ui, ic: &str, c: Color32, lado: f32) {
    let (q, _) = ui.allocate_exact_size(Vec2::splat(lado), Sense::hover());
    ui.painter().rect(q, redondeo(lado * 0.29), c.gamma_multiply(0.15), Stroke::new(1.0, c.gamma_multiply(0.32)), StrokeKind::Inside);
    icono::pintar(ui.painter(), q.center(), lado * 0.5, ic, c);
}
/// Botones del pie de una ventana, de derecha a izquierda.
pub fn pie(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), egui::Layout::right_to_left(Align::Center), f);
}
pub fn campo_con(ui: &mut Ui, s: &str, f: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(134.0, 32.0), egui::Layout::left_to_right(Align::Center), |ui| {
            ui.set_width(134.0);
            etiqueta(ui, s);
        });
        ui.vertical(f);
    });
}
pub fn cargando(ui: &mut Ui, s: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().color(tm().ac).size(16.0));
        suave(ui, s);
    });
    // el giro del indicador no necesita más
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
}
pub fn inicial(p: &egui::Painter, q: Rect, s: &str, c: Color32) {
    p.rect_filled(q, redondeo(q.width() * 0.25), c);
    let l = s.trim().chars().next().unwrap_or('?').to_uppercase().to_string();
    p.text(q.center(), Align2::CENTER_CENTER, l, FontId::new(q.height() * 0.5, negrita()), TINTA);
}

/// Lista de filas de la misma altura: solo se construyen las que se ven.
pub fn virtuales(ui: &mut Ui, n: usize, alto: f32, sep: f32, mut f: impl FnMut(&mut Ui, usize)) {
    let paso = alto + sep;
    let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), (n as f32 * paso - sep).max(0.0)), Sense::hover());
    let c = ui.clip_rect();
    let a = ((c.top() - q.top()) / paso).floor().max(0.0) as usize;
    let b = (((c.bottom() - q.top()) / paso).ceil().max(0.0) as usize).min(n);
    for i in a..b {
        let r = Rect::from_min_size(pos2(q.left(), q.top() + i as f32 * paso), vec2(q.width(), alto));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r).id_salt(i), |ui| f(ui, i));
    }
}
/// Fila de altura fija: icono, hasta tres líneas y botones a la derecha.
pub struct Fila<'a> {
    pub alto: f32,
    pub on: bool,
    pub clic: bool,
    pub apagada: bool,
    pub lado: f32,
    pub lineas: &'a [(&'a str, f32, bool)],
}
impl Default for Fila<'_> {
    fn default() -> Self {
        Self { alto: 56.0, on: false, clic: false, apagada: false, lado: 0.0, lineas: &[] }
    }
}
impl Fila<'_> {
    /// `ic` pinta el icono y `der` pone los botones, de derecha a izquierda.
    pub fn ver(self, ui: &mut Ui, ic: impl FnOnce(&mut Ui, Rect), der: impl FnOnce(&mut Ui)) -> Response {
        let g = tm();
        let nombre = self.lineas.first().map_or("", |x| x.0);
        let (q, r) = ui.allocate_exact_size(vec2(ui.available_width(), self.alto), if self.clic { Sense::click() } else { Sense::hover() });
        if self.clic {
            r.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, self.on, nombre));
        }
        if !ui.is_rect_visible(q) {
            return r;
        }
        let h = self.clic && (r.hovered() || r.has_focus());
        let f = if self.on { mezcla(g.ac, g.p2, 0.12) } else { panel(0.14) };
        ui.painter().rect(q, redondeo(12.0), f, Stroke::new(1.0, if self.on { g.ac } else if h { mezcla(g.ac, g.p2, 0.45) } else { g.l }), StrokeKind::Inside);
        let d = q.shrink2(vec2(12.0, 0.0));
        let der = ui.scope_builder(egui::UiBuilder::new().max_rect(d).layout(egui::Layout::right_to_left(Align::Center)), der).response.rect;
        let mut x = d.left();
        if self.lado > 0.0 {
            ic(ui, Rect::from_min_size(pos2(x, q.center().y - self.lado / 2.0), Vec2::splat(self.lado)));
            x += self.lado + 12.0;
        }
        let fin = if der.width() > 1.0 { der.left() - 12.0 } else { d.right() };
        let gs: Vec<_> = self.lineas.iter().filter(|l| !l.0.is_empty()).enumerate().map(|(k, l)| {
            let mut j = rico(l.0, l.1, if k == 0 && !self.apagada { g.tx } else { g.m }, l.2);
            j.wrap = egui::text::TextWrapping::truncate_at_width((fin - x).max(20.0));
            ui.painter().layout_job(j)
        }).collect();
        let mut y = q.center().y - gs.iter().map(|x| x.size().y).sum::<f32>() / 2.0;
        for l in gs {
            let a = l.size().y;
            ui.painter().galley(pos2(x, y), l, g.tx);
            y += a;
        }
        r
    }
}
/// Icono dentro de un cuadro, en un sitio concreto.
pub fn cuadro_en(ui: &Ui, q: Rect, ic: &str, c: Color32) {
    ui.painter().rect(q, redondeo(q.width() * 0.29), c.gamma_multiply(0.15), Stroke::new(1.0, c.gamma_multiply(0.32)), StrokeKind::Inside);
    icono::pintar(ui.painter(), q.center(), q.width() * 0.5, ic, c);
}
/// Muestras de color. Devuelve la que se pulsa.
pub fn muestras<'a>(ui: &mut Ui, l: impl IntoIterator<Item = (&'a str, &'a str, Color32)>, on: &str) -> Option<String> {
    let mut o = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for (k, n, c) in l {
            let (q, r) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
            let n = t(n);
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, k == on, &n));
            ui.painter().circle_filled(q.center(), 10.5, c);
            if k == on || r.hovered() || r.has_focus() {
                ui.painter().circle_stroke(q.center(), 12.5, Stroke::new(1.5, if k == on { tm().tx } else { tm().m }));
            }
            if (if n.is_empty() { r } else { r.on_hover_text(n) }).clicked() {
                o = Some(k.to_string());
            }
        }
    });
    o
}
