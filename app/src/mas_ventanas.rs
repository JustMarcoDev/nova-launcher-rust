//! Ventanas de capturas, copias, mundos, modpacks compartidos, rendimiento, skins y desinstalación.
use crate::app::*;
use crate::controles::*;
use crate::idioma::t;
use crate::mas;
use crate::paginas::copiar_texto;
use crate::ventanas::{cab, cab_inst, cerrar_pie, lista, s, Modal, ANCHA};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui};
use nova_core::error::Result;
use nova_core::ipc;
use serde_json::{json, Value};

/// Lo que se está haciendo en segundo plano y qué decir al acabar.
type Ya = Option<(Espera<Result<Value>>, &'static str)>;

// ---- Capturas ----
pub struct Capturas {
    l: Espera<Result<Value>>,
    de: String,
    filtro: String,
    /// La que se ve en grande: instancia y archivo.
    una: Option<(String, String)>,
    tags: String,
}
impl Capturas {
    pub fn nueva(a: &App, id: &str) -> Self {
        Self { l: Self::pedir(a), de: id.into(), filtro: "all".into(), una: None, tags: String::new() }
    }
    fn pedir(a: &App) -> Espera<Result<Value>> {
        a.espera(|c| ipc::atender(c, "shots:list", &json!({"id": "all"})))
    }
    fn ver(&mut self, x: &Value) {
        self.una = Some((s(x, "id").into(), s(x, "file").into()));
        self.tags = lista(&x["tags"]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
    }
}
fn nombre_inst(a: &App, id: &str) -> String {
    a.instancia(id).map_or_else(|| t("Instancia"), |i| s(i, "name").into())
}
impl Modal for Capturas {
    fn titulo(&self) -> &'static str { "capturas" }
    fn ancho(&self) -> f32 { 900.0 }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        if std::mem::take(&mut a.p.mas.capturas_viejas) {
            self.l = Self::pedir(a);
        }
        let todas = match self.l.ver() {
            None => {
                cab(a, ui, "camera", tm().ac, "Capturas", "Cargando…", true);
                return cargando(ui, "Cargando…");
            }
            Some(Err(e)) => {
                let m = e.msg.clone();
                cab(a, ui, "camera", tm().ac, "Capturas", "", true);
                return drop(texto(ui, &m, 13.0, ROJO, false));
            }
            Some(Ok(v)) => lista(v).to_vec(),
        };
        let de: Vec<&Value> = todas.iter().filter(|x| self.de == "all" || x["id"] == *self.de).collect();
        let mut tags: Vec<&str> = de.iter().flat_map(|x| lista(&x["tags"])).filter_map(Value::as_str).collect();
        tags.sort_unstable();
        tags.dedup();
        if !["all", "fav"].contains(&self.filtro.as_str()) && !tags.contains(&&self.filtro[1..]) {
            self.filtro = "all".into();
        }
        let v: Vec<&Value> = de.iter().copied().filter(|x| match self.filtro.as_str() { "all" => true, "fav" => x["fav"] == true, f => lista(&x["tags"]).iter().any(|y| *y == f[1..]) }).collect();
        let sub = if v.is_empty() { t("Sin capturas") } else {
            format!("{} {} {}", v.len(), t(if v.len() == 1 { "captura" } else { "capturas" }), if self.de == "all" { t("en todas las instancias") } else { format!("{} «{}»", t("en"), nombre_inst(a, &self.de)) })
        };
        cab(a, ui, "camera", tm().ac, "Capturas", &sub, true);
        if let Some(k) = self.una.clone().and_then(|u| v.iter().position(|x| x["id"] == *u.0 && x["file"] == *u.1)) {
            return self.grande(a, ui, &v, k);
        }
        self.una = None;
        let mut ids: Vec<&str> = todas.iter().map(|x| s(x, "id")).collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.len() > 1 || self.de != "all" {
            let n = |id: &str| todas.iter().filter(|x| x["id"] == id).count();
            let l = std::iter::once(("all", format!("{} ({})", t("Todas"), todas.len()), true)).chain(ids.iter().map(|i| (*i, format!("{} ({})", nombre_inst(a, i), n(i)), true)));
            if let Some(k) = chips(ui, l, &self.de) {
                self.de = k;
            }
        }
        let nf = de.iter().filter(|x| x["fav"] == true).count();
        if nf > 0 || !tags.is_empty() {
            let et: Vec<String> = tags.iter().map(|x| format!("#{x}")).collect();
            let l = [("all", "Todas".to_string(), true), ("fav", format!("★ {} ({nf})", t("Favoritas")), true)].into_iter().chain(et.iter().map(|x| (x.as_str(), x.replacen('#', "# ", 1), true)));
            if let Some(k) = chips(ui, l, &self.filtro) {
                self.filtro = k;
            }
        }
        if v.is_empty() {
            suave(ui, "Aún no hay capturas. Pulsa F2 dentro de Minecraft para hacer una.");
        }
        let (c, sep) = (4usize, 10.0);
        let w = (ui.available_width() - sep * (c - 1) as f32 - 12.0) / c as f32;
        let alto = w * 9.0 / 16.0;
        let mut abre = None;
        let max = (ui.ctx().content_rect().height() - 340.0).max(160.0);
        ScrollArea::vertical().id_salt("caps").max_height(max).min_scrolled_height(max).show(ui, |ui| virtuales(ui, v.len().div_ceil(c), alto + 22.0, sep, |ui, f| {
            let o = ui.max_rect().min;
            for (i, x) in v.iter().enumerate().skip(f * c).take(c) {
                let q = Rect::from_min_size(o + vec2((i - f * c) as f32 * (w + sep), 0.0), vec2(w, alto));
                let r = ui.interact(q, ui.scope_id().with(("cap", i)), Sense::click());
                let n = format!("{}{} · {}", if x["fav"] == true { "★ " } else { "" }, fecha(x["date"].as_u64().unwrap_or(0)), s(x, "file"));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &n));
                pintar_captura(a, ui, q, x);
                ui.painter().rect_stroke(q, 10.0, Stroke::new(1.0, if r.hovered() || r.has_focus() { tm().ac } else { tm().l }), StrokeKind::Inside);
                let mut j = rico(&n, 11.0, tm().m, false);
                j.wrap = egui::text::TextWrapping::truncate_at_width(w);
                let g = ui.painter().layout_job(j);
                ui.painter().galley(q.left_bottom() + vec2(2.0, 4.0), g, tm().m);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    abre = Some(i);
                }
            }
        }));
        if let Some(i) = abre {
            self.ver(v[i]);
        }
        let id = if self.de == "all" { v.first().map(|x| s(x, "id").to_string()).or(a.inst.first().map(|i| s(i, "id").into())) } else { Some(self.de.clone()) };
        pie(ui, |ui| {
            if principal(ui, "Aceptar") {
                a.cierra();
            }
            if let Some(id) = id {
                if boton(ui, "Abrir carpeta") {
                    a.orden("inst:open", json!({"id": id, "sub": "screenshots"}));
                }
            }
        });
    }
}
fn pintar_captura(a: &App, ui: &Ui, q: Rect, x: &Value) {
    ui.painter().rect_filled(q, 10.0, tm().p2);
    a.img.pintar(ui.painter(), q, &format!("file:{}", s(x, "path")), 10.0, Color32::WHITE);
    if x["clip"] == true {
        ui.painter().circle_filled(q.center(), 20.0, Color32::from_black_alpha(150));
        crate::icono::pintar(ui.painter(), q.center() + vec2(1.0, 0.0), 20.0, "play", Color32::WHITE);
    }
}
impl Capturas {
    fn grande(&mut self, a: &mut App, ui: &mut Ui, v: &[&Value], k: usize) {
        let x = v[k];
        let w = ui.available_width();
        let alto = (ui.ctx().content_rect().height() - 390.0).clamp(180.0, w * 9.0 / 16.0);
        let (z, _) = ui.allocate_exact_size(vec2(w, alto), Sense::hover());
        pintar_captura(a, ui, Rect::from_center_size(z.center(), vec2(alto * 16.0 / 9.0, alto)), x);
        let d = json!({"id": x["id"], "file": x["file"]});
        ui.vertical_centered(|ui| dato(ui, &format!("{} · {} · {}", nombre_inst(a, s(x, "id")), fecha(x["date"].as_u64().unwrap_or(0)), s(x, "file")), 12.0, tm().m, false));
        ui.horizontal(|ui| {
            campo_de(ui, "etq", &mut self.tags, "Etiquetas separadas por comas", w - 180.0, 120, false);
            if mini(ui, "Guardar etiquetas", Tipo::Normal) {
                let l: Vec<&str> = self.tags.split([',', ';']).map(str::trim).filter(|x| !x.is_empty()).collect();
                let mut d = d.clone();
                d["tags"] = json!(l);
                self.cambia(a, "shots:tag", d, "Etiquetas guardadas ✓");
            }
        });
        let hacer = |que: &str| json!({"id": d["id"], "file": d["file"], "what": que});
        pie(ui, |ui| {
            if principal(ui, "Volver") {
                self.una = None;
            }
            if si(ui, k + 1 < v.len(), |ui| boton(ui, "Siguiente")) {
                self.ver(v[k + 1]);
            }
            if si(ui, k > 0, |ui| boton(ui, "Anterior")) {
                self.ver(v[k - 1]);
            }
            if mini(ui, "Borrar", Tipo::Peligro) {
                let d = hacer("borrar");
                a.pregunta("¿Borrar esta captura? Irá a la papelera.", |a| a.pide("shots:do", d, |a, r| {
                    a.flash(match r { Ok(_) => "Captura borrada".into(), Err(e) => e.msg });
                    a.p.mas.capturas_viejas = true;
                }));
            }
            if x["clip"] != true && mini(ui, "Copiar", Tipo::Normal) {
                a.pide("shots:do", hacer("copiar"), |a, r| a.flash(match r { Ok(_) => "Captura copiada ✓".into(), Err(e) => e.msg }));
            }
            if mini(ui, "Abrir", Tipo::Normal) {
                a.orden("shots:do", hacer("abrir"));
            }
            if mini(ui, if x["fav"] == true { "★ Favorita" } else { "☆ Favorita" }, Tipo::Normal) {
                let mut d = d.clone();
                d["fav"] = json!(x["fav"] != true);
                self.cambia(a, "shots:tag", d, "");
            }
        });
    }
    fn cambia(&mut self, a: &mut App, canal: &'static str, d: Value, ok: &str) {
        match a.ya(canal, d) {
            Ok(_) => {
                self.l = Self::pedir(a);
                if !ok.is_empty() {
                    a.flash(ok);
                }
            }
            Err(e) => a.flash(e.msg),
        }
    }
}

// ---- Copias de seguridad ----
pub struct Copias {
    id: String,
    i: Value,
    l: Option<Result<Value>>,
    ya: Ya,
}
impl Copias {
    pub fn nueva(a: &App, id: &str) -> Self {
        Self { id: id.into(), i: a.instancia(id).cloned().unwrap_or(Value::Null), l: Some(a.ya("bk:list", json!(id))), ya: None }
    }
}
impl Modal for Copias {
    fn titulo(&self) -> &'static str { "copias" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab_inst(a, ui, &self.i.clone(), "Copias de seguridad", &format!("Mundos de «{}»", s(&self.i, "name")));
        if let Some((r, ok)) = self.ya.as_mut().and_then(|(e, ok)| Some((e.tomar()?, *ok))) {
            self.ya = None;
            self.l = Some(a.ya("bk:list", json!(self.id)));
            a.flash(match r { Ok(r) if r["file"].is_null() && ok.starts_with("Copia") && r["none"] == true => "Esta instancia todavía no tiene mundos".into(), Ok(_) => ok.into(), Err(e) => e.msg });
        }
        if a.cfg["autoBackup"] == false {
            suave(ui, "Las copias automáticas están desactivadas (Ajustes → Juego).");
        } else {
            suave(ui, &format!("Se hacen solas antes de actualizar mods. Se conservan las últimas {}.", a.cfg["backupKeep"].as_u64().unwrap_or(8)));
        }
        suave(ui, "Al restaurar, antes se guarda otra copia de los mundos actuales.");
        let libre = self.ya.is_none();
        let id = self.id.clone();
        ui.horizontal_wrapped(|ui| {
            if si(ui, libre, |ui| principal(ui, "Crear copia ahora")) {
                let d = json!(id);
                self.ya = Some((a.espera(move |c| ipc::atender(c, "bk:create", &d)), "Copia creada ✓"));
            }
            if boton(ui, "Abrir carpeta") {
                a.orden("bk:open", json!(id));
            }
        });
        if !libre {
            cargando(ui, "Un momento…");
        }
        match &self.l {
            Some(Ok(v)) if !lista(v).is_empty() => {
                let l = lista(v).to_vec();
                for b in &l {
                    let m = s(b, "reason");
                    let n = if b["auto"] == true { t("Automática") } else { let mut c = t(m).chars().collect::<Vec<_>>(); if let Some(x) = c.first_mut() { *x = x.to_uppercase().next().unwrap_or(*x) } c.into_iter().collect() };
                    let d = format!("{} · {}", fecha(b["date"].as_u64().unwrap_or(0)), tamano(b["size"].as_u64().unwrap_or(0)));
                    let k = json!({"id": id, "file": b["file"]});
                    ui.push_id(s(b, "file"), |ui| Fila { alto: 56.0, lado: 38.0, lineas: &[(&n, 13.5, true), (&d, 12.0, false)], ..Default::default() }.ver(ui, |ui, q| cuadro_en(ui, q, "folder", tm().ac), |ui| {
                        if si(ui, libre, |ui| mini(ui, "Borrar", Tipo::Peligro)) {
                            let (id, k) = (id.clone(), k.clone());
                            a.pregunta("¿Borrar esta copia de seguridad?", move |a| {
                                if let Err(e) = a.ya("bk:del", k) {
                                    a.flash(e.msg);
                                }
                                let m = Copias::nueva(a, &id);
                                a.abre(m);
                            });
                        }
                        if si(ui, libre, |ui| mini(ui, "Restaurar", Tipo::Normal)) {
                            let (id, k) = (id.clone(), k.clone());
                            a.pregunta("¿Restaurar esta copia? Los mundos actuales se sustituyen (antes se guarda otra copia).", move |a| {
                                let mut m = Copias::nueva(a, &id);
                                m.ya = Some((a.espera(move |c| ipc::atender(c, "bk:restore", &k)), "Mundos restaurados ✓"));
                                a.abre(m);
                            });
                        }
                    }));
                }
            }
            Some(Err(e)) => drop(texto(ui, &e.msg.clone(), 13.0, ROJO, false)),
            _ => drop(suave(ui, "Todavía no hay copias. Pulsa «Crear copia ahora» o actualiza un mod y se hará sola.")),
        }
        cerrar_pie(a, ui, "Aceptar");
    }
}

// ---- Copiar un mundo a otra instancia ----
pub struct CopiarMundo {
    w: Value,
    a: String,
    ya: Option<Espera<Result<Value>>>,
}
impl CopiarMundo {
    pub fn nueva(w: Value) -> Self {
        Self { w, a: String::new(), ya: None }
    }
}
impl Modal for CopiarMundo {
    fn titulo(&self) -> &'static str { "copiar-mundo" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "globe", tm().ac, &format!("Copiar «{}»", s(&self.w, "name")), "Se copia entero; el original no se toca", true);
        let l: Vec<(String, String)> = a.inst.iter().map(|i| (s(i, "id").into(), format!("{} · {} {}", s(i, "name"), s(i, "ld"), s(i, "mc")))).collect();
        if self.a.is_empty() {
            self.a = l.iter().find(|x| self.w["inst"] != *x.0).or(l.first()).map_or(String::new(), |x| x.0.clone());
        }
        campo_con(ui, "Instancia", |ui| {
            selector(ui, "cma", &mut self.a, &l, 340.0);
        });
        if a.instancia(&self.a).is_some_and(|i| i["mc"] != self.w["mc"]) {
            aviso(ui, AMARILLO, "Esa instancia es de otra versión de Minecraft: al abrir el mundo se convierte y puede perder cosas. Es una copia, así que el original sigue igual.");
        }
        if let Some(r) = self.ya.as_mut().and_then(|e| e.tomar()) {
            a.cierra();
            a.flash(match r { Ok(_) => "Mundo copiado ✓".into(), Err(e) => e.msg });
            a.leer_instancias();
            if a.pag == Pag::Mundos {
                mas::cargar(a, Pag::Mundos);
            }
        }
        pie(ui, |ui| {
            let libre = self.ya.is_none();
            if si(ui, libre && !self.a.is_empty(), |ui| principal(ui, if libre { "Copiar" } else { "Copiando…" })) {
                let d = json!({"id": self.w["inst"], "world": self.w["folder"], "to": self.a});
                self.ya = Some(a.espera(move |c| ipc::atender(c, "worlds:copy", &d)));
            }
            if boton(ui, "Cancelar") {
                a.cierra();
            }
        });
    }
}

// ---- Compartir modpack ----
pub struct Compartir {
    i: Value,
    r: Espera<Result<Value>>,
    web: bool,
}
impl Compartir {
    pub fn nuevo(a: &App, id: &str) -> Self {
        let d = json!(id);
        Self { i: a.instancia(id).cloned().unwrap_or(Value::Null), r: a.espera(move |c| ipc::atender(c, "share:make", &d)), web: true }
    }
}
impl Modal for Compartir {
    fn titulo(&self) -> &'static str { "compartir" }
    fn ancho(&self) -> f32 { 620.0 }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab_inst(a, ui, &self.i.clone(), "Compartir modpack", "Un enlace con los mods, texturas y shaders para que otra persona lo instale (sin mundos ni cuentas)");
        match self.r.ver() {
            None => return cargando(ui, "Preparando el enlace…"),
            Some(Err(e)) => drop(texto(ui, &e.msg.clone(), 13.0, ROJO, false)),
            Some(Ok(v)) => {
                let n = v["shared"].as_u64().unwrap_or(0);
                texto(ui, &if n == 1 { "1 archivo incluido en el enlace".into() } else { format!("{n} archivos incluidos en el enlace") }, 13.5, tm().tx, true);
                let f = lista(&v["left"]);
                if !f.is_empty() {
                    texto(ui, &format!("Se quedan fuera del enlace porque no están en Modrinth ({})", f.len()), 12.5, AMARILLO, false);
                    ScrollArea::vertical().id_salt("fuera").max_height(110.0).show(ui, |ui| for x in f {
                        dato(ui, &format!("•  {}", s(x, "file")), 12.0, tm().m, false);
                    });
                }
                etiqueta(ui, "Formato");
                if let Some(k) = chips(ui, [("web", "Página web".to_string(), true), ("app", "Abrir en Nova".to_string(), true)], if self.web { "web" } else { "app" }) {
                    self.web = k == "web";
                }
                suave(ui, if self.web { "Página web: funciona aunque quien lo reciba aún no tenga el launcher; ahí podrá descargarlo." } else { "Abrir en Nova: se abre directamente el launcher (hay que tenerlo instalado)." });
                let u = s(v, if self.web { "web" } else { "app" }).to_string();
                fila(ui, tm().l, |ui| corto(ui, &u, 12.0, tm().m, false));
                if n == 0 && f.is_empty() {
                    suave(ui, "Esta instancia no tiene mods, texturas ni shaders: el enlace solo lleva la versión y el cargador.");
                }
                pie(ui, |ui| {
                    if principal(ui, "Copiar enlace") {
                        copiar_texto(a, u, "Enlace copiado ✓");
                    }
                    if boton(ui, "Cerrar") {
                        a.cierra();
                    }
                });
                return;
            }
        }
        cerrar_pie(a, ui, "Aceptar");
    }
}

// ---- Añadir modpack ----
#[derive(Default)]
pub struct Anadir {
    texto: String,
    /// Lo que se va a instalar: `{text}` o `{file}`.
    de: Value,
    mira: Option<Espera<Result<Value>>>,
    v: Option<Value>,
    elige: Option<Espera<Result<Value>>>,
    pone: Option<Espera<Result<Value>>>,
    reemplaza: bool,
    error: String,
}
impl Anadir {
    pub fn de_enlace(a: &App, l: String) -> Self {
        let mut m = Self { texto: l.clone(), ..Default::default() };
        m.mirar(a, json!({"text": l}));
        m
    }
    #[cfg(test)]
    pub fn con(v: Value) -> Self {
        Self { v: Some(v), de: json!({"text": "x"}), ..Default::default() }
    }
    fn mirar(&mut self, a: &App, d: Value) {
        self.error.clear();
        self.de = d.clone();
        self.mira = Some(a.espera(move |c| ipc::atender(c, "pack:preview", &d)));
    }
    fn inicio(&mut self, a: &mut App, ui: &mut Ui) {
        campo_con(ui, "Pegar enlace o código", |ui| {
            let w = ui.available_width();
            let r = campo_de(ui, "enl", &mut self.texto, "nova://pack?d=… o el enlace de la página web", w, 200_000, false);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.texto.trim().is_empty() {
                self.mirar(a, json!({"text": self.texto.trim()}));
            }
        });
        suave(ui, "Archivos admitidos: .mrpack o .zip exportado por Nova");
        if !self.error.is_empty() {
            texto(ui, &self.error, 12.5, ROJO, false);
        }
        if self.mira.is_some() {
            cargando(ui, "Leyendo el modpack…");
        }
        pie(ui, |ui| {
            if si(ui, self.mira.is_none() && !self.texto.trim().is_empty(), |ui| principal(ui, "Continuar")) {
                self.mirar(a, json!({"text": self.texto.trim()}));
            }
            if si(ui, self.elige.is_none() && self.mira.is_none(), |ui| boton(ui, "Elegir archivo…")) {
                self.elige = Some(a.espera(|c| ipc::atender(c, "pack:pick", &Value::Null)));
            }
            if boton(ui, "Buscar en Modrinth") {
                a.cierra();
                a.p.mods.clase = "modpack".into();
                a.ve(Pag::Mods);
            }
        });
    }
}
impl Modal for Anadir {
    fn titulo(&self) -> &'static str { "anadir" }
    fn ancho(&self) -> f32 { 620.0 }
    fn obligada(&self) -> bool {
        self.pone.is_some()
    }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "puzzle", tm().ac, "Añadir modpack", "Desde un enlace, un archivo o Modrinth", self.pone.is_none());
        if let Some(r) = self.elige.as_mut().and_then(|e| e.tomar()) {
            self.elige = None;
            if let Some(f) = r.ok().and_then(|r| r["file"].as_str().map(String::from)) {
                self.mirar(a, json!({"file": f}));
            }
        }
        if let Some(r) = self.mira.as_mut().and_then(|e| e.tomar()) {
            self.mira = None;
            match r {
                Ok(v) if !s(&v, "unsupported").is_empty() => self.error = s(&v, "unsupported").into(),
                Ok(v) => self.v = Some(v),
                Err(e) => self.error = e.msg,
            }
        }
        if let Some(r) = self.pone.as_mut().and_then(|e| e.tomar()) {
            self.pone = None;
            match r {
                Ok(r) => {
                    a.leer_instancias();
                    let n = lista(&r["failed"]).len();
                    let x = format!("{} {}", t("Modpack instalado:"), s(&r["ins"], "name"));
                    a.flash(if n > 0 { format!("{x} ({})", t(&format!("faltan {n} archivos"))) } else { x });
                    a.cierra();
                    a.ve(Pag::Instancias);
                    return;
                }
                Err(e) => self.error = e.msg,
            }
        }
        let Some(v) = &self.v else { return self.inicio(a, ui) };
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        texto(ui, s(v, "name"), 19.0, tm().tx, true);
        dato(ui, &format!("{} {} · Minecraft {}", s(v, "ld"), s(v, "lv"), s(v, "mc")), 13.0, tm().m, false);
        let l: Vec<(&str, String)> = [("Mods", n("mods").to_string()), ("Texturas", n("resourcepacks").to_string()), ("Shaders", n("shaders").to_string()), ("Tamaño estimado", tamano(n("size"))), ("Memoria RAM", format!("{} GB", n("ram")))].into_iter().filter(|x| !["0", "0 GB", "0 KB"].contains(&x.1.as_str())).collect();
        mas::en_columnas(ui, l.len(), 100.0, 8.0, 84.0, |ui, k, w| mas::dato_grande(ui, w, l[k].0, &l[k].1, ""));
        if n("missing") > 0 {
            aviso(ui, AMARILLO, &format!("Faltan archivos que ya no están en Modrinth: {}", n("missing")));
        }
        let hay = s(&v["exists"], "name").to_string();
        if !hay.is_empty() {
            texto(ui, &format!("Ya tienes una instancia llamada «{hay}»"), 13.0, tm().tx, true);
            if let Some(k) = chips(ui, [("copy", "Crear copia".to_string(), true), ("replace", "Reemplazar".to_string(), true)], if self.reemplaza { "replace" } else { "copy" }) {
                self.reemplaza = k == "replace";
            }
            suave(ui, if self.reemplaza { "Se instala la nueva y después se borra la existente. Antes se guarda una copia de sus mundos." } else { "Se crea otra instancia con el nombre y un número; la existente no se toca." });
        }
        if !self.error.is_empty() {
            texto(ui, &self.error, 12.5, ROJO, false);
        }
        if self.pone.is_some() {
            cargando(ui, if a.estado.is_empty() { "Instalando…" } else { &a.estado });
            if let Some(p) = a.pct {
                let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
                ui.painter().rect_filled(q, 3.0, Color32::from_white_alpha(24));
                ui.painter().rect_filled(Rect::from_min_size(q.min, vec2(q.width() * p.clamp(0.0, 1.0), 6.0)), 3.0, tm().ac);
            }
        }
        let (mut va, mut vuelve) = (false, false);
        pie(ui, |ui| {
            let libre = self.pone.is_none();
            va = si(ui, libre, |ui| principal(ui, if libre { "Instalar" } else { "Instalando…" }));
            vuelve = si(ui, libre, |ui| boton(ui, "Atrás"));
        });
        if va {
            let mut d = self.de.clone();
            d["mode"] = json!(if self.reemplaza && !hay.is_empty() { "replace" } else { "copy" });
            self.error.clear();
            self.pone = Some(a.espera(move |c| ipc::atender(c, "pack:install", &d)));
        }
        if vuelve {
            self.v = None;
        }
    }
}

// ---- Probar rendimiento ----
pub struct Banco {
    id: String,
    v: Value,
    error: String,
    corriendo: bool,
}
impl Banco {
    pub fn nuevo(a: &App) -> Self {
        // la última que se usó puede estar ya borrada
        let id = a.instancia(&a.sel.inst).or(a.inst.first()).map_or("", |i| s(i, "id"));
        let mut b = Self { id: id.into(), v: Value::Null, error: String::new(), corriendo: false };
        b.leer(a);
        b
    }
    fn leer(&mut self, a: &App) {
        self.v = a.ya("bench:info", json!(self.id)).unwrap_or_else(|e| json!({"why": e.msg}));
        self.corriendo = self.v["busy"] == true;
    }
    #[cfg(test)]
    pub fn con(id: &str, v: Value) -> Self {
        Self { id: id.into(), v, error: String::new(), corriendo: false }
    }
}
fn consejos(r: &Value) -> Vec<String> {
    let n = |k: &str| r[k].as_f64().unwrap_or(0.0);
    let (avg, low, u) = (n("avg"), n("low1"), n("ramUsed"));
    let heap = if n("heap") > 0.0 { n("heap") } else { n("ram") * 1024.0 };
    let mut o = vec![if avg < 30.0 {
        format!("Va muy justo ({avg:.0} FPS): baja la distancia de render a 8 o menos, activa el Modo FPS del mod y añade Sodium y Lithium.")
    } else if avg < 60.0 {
        "Por debajo de 60 FPS: activa el Modo FPS del mod (meta 60) e instala Sodium; Lithium ayuda si hay mucho movimiento.".into()
    } else if avg < 120.0 {
        format!("Rinde bien ({avg:.0} FPS). Sodium y Lithium subirían la fluidez, pero no hacen falta.")
    } else {
        format!("Rendimiento de sobra ({avg:.0} FPS): puedes subir la distancia de render o usar shaders.")
    }];
    if low < avg * 0.5 {
        o.push(format!("Hay tirones (el 1 % más bajo es {low:.0} FPS frente a {avg:.0} de media): prueba «Pocos tirones» en las opciones de la instancia y no pongas más RAM de la necesaria."));
    }
    if u > heap * 0.85 {
        o.push(format!("La memoria iba casi llena ({u:.0} de {heap:.0} MB): sube la RAM."));
    } else if heap > 6144.0 && u < heap * 0.3 {
        o.push(format!("Usó solo {u:.0} MB de {heap:.0} MB: puedes bajar la RAM y reducir tirones del recolector."));
    }
    if r["fpsMode"] != true && avg < 60.0 {
        o.push("El Modo FPS estaba apagado: vuelve a probar con él activado para comparar.".into());
    }
    o
}
impl Modal for Banco {
    fn titulo(&self) -> &'static str { "banco" }
    fn ancho(&self) -> f32 { ANCHA }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "bolt", tm().ac, "Probar rendimiento", "Abre Minecraft en un mundo de prueba, mide los FPS y se cierra solo", true);
        if let Some(r) = a.p.mas.banco.take() {
            self.leer(a);
            self.corriendo = false;
            if r["ok"] != true {
                self.error = Some(s(&r, "why")).filter(|w| !w.is_empty()).unwrap_or("La prueba falló").into();
            }
        }
        if a.inst.is_empty() {
            suave(ui, "Todavía no tienes instancias. Elige una versión y pulsa Lanzar juego, o importa un modpack.");
            return cerrar_pie(a, ui, "Aceptar");
        }
        let l: Vec<(String, String)> = a.inst.iter().map(|i| (s(i, "id").into(), format!("{} · {} · {}", s(i, "name"), s(i, "mc"), s(i, "ld")))).collect();
        let why = s(&self.v, "why").to_string();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled_ui(!self.corriendo, |ui| selector(ui, "bi", &mut self.id, &l, 340.0)).inner {
                self.error.clear();
                self.leer(a);
            }
            if si(ui, !self.corriendo && why.is_empty(), |ui| principal(ui, if self.corriendo { "Probando…" } else { "Probar rendimiento" })) {
                self.error.clear();
                match a.ya("bench:run", json!(self.id)) {
                    Ok(r) if r["ok"] == true => self.corriendo = true,
                    Ok(r) => self.error = match s(&r, "why") { "running" => "Cierra Minecraft antes de hacer la prueba", "busy" => "Ya hay una prueba en marcha", "" => "No se pudo empezar", w => w }.into(),
                    Err(e) => self.error = e.msg,
                }
            }
        });
        if !why.is_empty() {
            suave(ui, &why);
        } else if self.corriendo {
            cargando(ui, "Probando… se abrirá Minecraft y se cerrará solo. No uses el ratón en la ventana del juego.");
        }
        if !self.error.is_empty() {
            texto(ui, &self.error, 13.0, ROJO, false);
        }
        let h = lista(&self.v["history"]).to_vec();
        if let Some(u) = h.last() {
            let ant = h.len().checked_sub(2).map(|k| &h[k]);
            let n = |x: &Value, k: &str| x[k].as_f64().unwrap_or(0.0);
            let tres = [("FPS medios", "avg", ""), ("1 % más bajo", "low1", ""), ("RAM usada", "ramUsed", " MB")];
            mas::en_columnas(ui, 3, 180.0, 10.0, 84.0, |ui, j, w| {
                let (tit, k, un) = tres[j];
                let sub = ant.map_or(String::new(), |p| {
                    let d = n(u, k) - n(p, k);
                    format!("{} {:.0} · {}{:.0}", t("Antes:"), n(p, k), if d >= 0.0 { "▲ +" } else { "▼ −" }, d.abs())
                });
                mas::dato_grande(ui, w, tit, &format!("{:.0}{un}", n(u, k)), &sub);
            });
            dato(ui, &format!("Minecraft {} · {} · {} mods · RAM {} GB · {} · {}", s(u, "mc"), s(u, "ld"), u["mods"], u["ram"], t(if u["fpsMode"] == true { "Modo FPS activo" } else { "Modo FPS apagado" }), fecha(u["t"].as_u64().unwrap_or(0))), 11.5, tm().m, false);
            for c in consejos(u) {
                dato(ui, &format!("•  {}", t(&c)), 12.5, tm().tx, false);
            }
            let rec = lista(&u["recs"]);
            ui.horizontal_wrapped(|ui| {
                if !rec.is_empty() {
                    let q = rec.iter().map(|r| t(s(r, "txt"))).collect::<Vec<_>>().join(", ");
                    if mini(ui, &format!("{} ({q})", t("Aplicar recomendaciones")), Tipo::Principal) {
                        match a.ya("bench:apply", json!({"id": self.id, "t": u["t"]})) {
                            Ok(_) => {
                                a.leer_instancias();
                                a.flash("Recomendaciones aplicadas ✓ Vuelve a probar para comparar");
                            }
                            Err(e) => a.flash(e.msg),
                        }
                    }
                }
                if mini(ui, "Borrar historial", Tipo::Normal) {
                    let id = self.id.clone();
                    a.pregunta("¿Borrar el historial de pruebas de esta instancia?", move |a| {
                        if let Err(e) = a.ya("bench:clear", json!(id)) {
                            a.flash(e.msg);
                        }
                        let mut m = Banco::nuevo(a);
                        m.id = id;
                        m.leer(a);
                        a.abre(m);
                    });
                }
            });
            if h.len() > 1 {
                linea_fps(ui, &h);
            }
        } else if why.is_empty() && !self.corriendo {
            suave(ui, "Todavía no hay pruebas de esta instancia.");
        }
        cerrar_pie(a, ui, "Aceptar");
    }
}
/// FPS medio y 1 % más bajo de cada prueba.
fn linea_fps(ui: &mut Ui, h: &[Value]) {
    let g = tm();
    let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
    ui.painter().rect_filled(q, redondeo(10.0), panel(0.14));
    let z = q.shrink2(vec2(14.0, 20.0));
    let max = h.iter().filter_map(|x| x["avg"].as_f64()).fold(10.0, f64::max);
    ui.painter().text(q.min + vec2(8.0, 4.0), Align2::LEFT_TOP, format!("{max:.0} FPS"), FontId::proportional(10.5), g.m);
    for (k, c) in [("low1", g.m), ("avg", g.ac)] {
        let l: Vec<_> = h.iter().enumerate().map(|(i, x)| pos2(z.left() + z.width() * i as f32 / (h.len() - 1) as f32, z.bottom() - z.height() * (x[k].as_f64().unwrap_or(0.0) / max) as f32)).collect();
        ui.painter().add(egui::Shape::line(l.clone(), Stroke::new(2.0, c)));
        for (i, p) in l.into_iter().enumerate() {
            ui.painter().circle_filled(p, 3.0, c);
            ui.interact(Rect::from_center_size(p, vec2(14.0, 14.0)), ui.scope_id().with((k, i)), Sense::hover()).on_hover_text(format!("{} · {:.0} FPS", fecha(h[i]["t"].as_u64().unwrap_or(0)), h[i][k].as_f64().unwrap_or(0.0)));
        }
    }
    ui.horizontal(|ui| for (c, n) in [(g.ac, "FPS medio"), (g.m, "1 % más bajo")] {
        let (p, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
        ui.painter().circle_filled(p.center(), 4.0, c);
        suave(ui, n);
    });
}

// ---- Logros favoritos ----
pub struct Favoritos {
    l: Vec<Value>,
    on: Vec<String>,
}
impl Favoritos {
    pub fn nueva(v: &Value) -> Self {
        Self { l: lista(&v["list"]).iter().filter(|x| x["got"] == true).cloned().collect(), on: lista(&v["favs"]).iter().map(|x| s(x, "id").into()).collect() }
    }
}
impl Modal for Favoritos {
    fn titulo(&self) -> &'static str { "favoritos" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "trophy", tm().ac, "Logros favoritos", "Elige hasta 3 de los que ya has conseguido", true);
        if self.l.is_empty() {
            suave(ui, "Aún no has conseguido ningún logro.");
            return cerrar_pie(a, ui, "Aceptar");
        }
        ScrollArea::vertical().id_salt("favs").max_height(380.0).show(ui, |ui| {
            for x in &self.l {
                let id = s(x, "id");
                let on = self.on.iter().any(|f| f == id);
                let (n, d) = (t(s(x, "name")), t(s(x, "desc")));
                let r = ui.push_id(id, |ui| Fila { alto: 52.0, on, clic: true, apagada: !on && self.on.len() >= 3, lado: 34.0, lineas: &[(&n, 13.5, true), (&d, 12.0, false)] }.ver(ui, |ui, q| cuadro_en(ui, q, "trophy", mas::color_nivel(s(x, "tier"))), |_| {})).inner;
                if r.clicked() {
                    if on {
                        self.on.retain(|f| f != id);
                    } else if self.on.len() < 3 {
                        self.on.push(id.into());
                    }
                }
            }
        });
        pie(ui, |ui| {
            if principal(ui, "Guardar") {
                match a.ya("perfil:fav", json!(self.on)) {
                    Ok(_) => a.flash("Favoritos guardados ✓"),
                    Err(e) => a.flash(e.msg),
                }
                a.cierra();
                mas::cargar(a, a.pag);
            }
            if boton(ui, "Cancelar") {
                a.cierra();
            }
        });
    }
}

// ---- Nombre de una skin ----
pub struct NombreSkin {
    id: String,
    n: String,
}
impl NombreSkin {
    pub fn nueva(x: &Value) -> Self {
        Self { id: s(x, "id").into(), n: s(x, "name").into() }
    }
}
impl Modal for NombreSkin {
    fn titulo(&self) -> &'static str { "nombre-skin" }
    fn ancho(&self) -> f32 { 420.0 }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        cab(a, ui, "skin", tm().ac, "Editar nombre", "", true);
        let w = ui.available_width();
        let r = campo_de(ui, "ns", &mut self.n, "Nombre de la skin", w, 40, false);
        let intro = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        pie(ui, |ui| {
            if principal(ui, "Guardar nombre") || intro {
                match a.ya("skin:rename", json!({"id": self.id, "name": self.n.trim()})) {
                    Ok(_) => {
                        a.cierra();
                        mas::cargar_skins(a);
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

// ---- Desinstalar ----
#[derive(Default)]
pub struct Desinstalar {
    modo: Option<usize>,
}
const MODOS: [(&str, &str, &str, &str); 3] = [
    ("cuentas", "user", "Desinstalar y conservar mis cuentas premium", "Borra instancias, mundos, mods y ajustes. Se quedan tus cuentas de Microsoft con su configuración"),
    ("todo", "trash", "Desinstalar todo", "Quita el programa y borra todos los datos: instancias, mundos, mods, cuentas y ajustes"),
    ("programa", "box", "Solo el programa", "Quita Nova Launcher y deja tus datos para cuando lo reinstales"),
];
impl Modal for Desinstalar {
    fn titulo(&self) -> &'static str { "desinstalar" }
    fn ui(&mut self, a: &mut App, ui: &mut Ui) {
        if let Some(k) = self.modo {
            let m = MODOS[k];
            cab(a, ui, m.1, ROJO, "¿Seguro?", m.2, true);
            aviso(ui, ROJO, m.3);
            if k != 2 {
                texto(ui, "Esto no se puede deshacer.", 13.0, tm().tx, true);
            }
            suave(ui, "El archivo del programa va a la papelera de Windows.");
            return pie(ui, |ui| {
                if mini(ui, "Desinstalar", Tipo::Peligro) {
                    a.orden("app:uninstall", json!(m.0));
                }
                if boton(ui, "Atrás") {
                    self.modo = None;
                }
            });
        }
        cab(a, ui, "trash", ROJO, "Desinstalar Nova Launcher", "Elige qué quieres hacer con tus datos", true);
        let premium = lista(&a.cfg["accounts"]).iter().any(|c| c["type"] == "microsoft");
        for (k, m) in MODOS.iter().enumerate() {
            let d = t(if k == 0 && !premium { "Ahora no tienes ninguna cuenta premium, así que se borrará todo" } else { m.3 });
            let r = ui.push_id(k, |ui| Fila { alto: 64.0, clic: true, lado: 40.0, lineas: &[(&t(m.2), 13.5, true), (&d, 12.0, false)], ..Default::default() }.ver(ui, |ui, q| cuadro_en(ui, q, m.1, if k == 1 { ROJO } else { tm().ac }), |_| {})).inner;
            if r.on_hover_text(&d).clicked() {
                self.modo = Some(k);
            }
        }
        pie(ui, |ui| if boton(ui, "Cancelar") {
            a.cierra();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consejos_segun_el_resultado() {
        let l = consejos(&json!({"avg": 45.0, "low1": 15.0, "ramUsed": 3900, "ram": 4}));
        assert_eq!(l.len(), 4);
        assert!(l[0].starts_with("Por debajo de 60") && l[1].contains("15 FPS frente a 45") && l[2].contains("3900 de 4096"));
        assert_eq!(consejos(&json!({"avg": 200.0, "low1": 150.0, "ramUsed": 2000, "ram": 4})).len(), 1);
    }
}
