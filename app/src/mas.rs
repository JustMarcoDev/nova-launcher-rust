//! Servidores, Mundos, Logros, Perfil, Estadísticas y Skin. Los datos se piden al entrar y se sueltan al salir.
use crate::app::*;
use crate::controles::*;
use crate::figura::{self, Figura};
use crate::idioma::t;
use crate::lamina;
use crate::mas_ventanas as mv;
use crate::ventanas::{lista, s};
use egui::{pos2, vec2, Align, Align2, Color32, FontId, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use nova_core::error::Result;
use nova_core::{ipc, logros::CATEGORIAS, sistema};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Default)]
pub struct Mas {
    /// De qué página es lo que hay guardado.
    pag: Option<Pag>,
    /// Lo que responde el núcleo para la página que se ve.
    d: Option<Espera<Result<Value>>>,
    v: Value,
    fallo: String,
    /// Servidores: estado de cada dirección.
    srv: Option<Espera<Value>>,
    estado: Value,
    nuevo: (String, String),
    /// Mundos.
    q: String,
    pub mundo_de: String,
    orden: String,
    haciendo: Option<String>,
    /// Logros.
    filtro: String,
    cat: String,
    /// Estadísticas.
    periodo: String,
    /// Perfil y Skin.
    pub fig: Figura,
    cara: String,
    ver_skin: String,
    capa: String,
    pub cuenta: Option<Espera<Result<Value>>>,
    pub mojang: Value,
    pub capturas_viejas: bool,
    pub banco: Option<Value>,
}

pub fn color_nivel(n: &str) -> Color32 {
    color(match n { "s" => "#c3ccda", "g" => "#f5c542", "p" => "#6fe3f2", _ => "#d58a4a" }).unwrap_or(Color32::WHITE)
}
fn nivel(n: &str) -> &'static str {
    match n { "s" => "Plata", "g" => "Oro", "p" => "Platino", _ => "Bronce" }
}
/// Horas para leer de un vistazo: «12 h», «1,5 h» o «20 min».
pub fn horas(ms: u64) -> String {
    let h = ms as f64 / 3_600_000.0;
    if h >= 10.0 { format!("{h:.0} h") } else if h >= 1.0 { format!("{h:.1} h").replace('.', ",") } else { format!("{:.0} min", h * 60.0) }
}

/// Al entrar en una página (y al recargarla).
pub fn cargar(a: &mut App, p: Pag) {
    let m = &mut a.p.mas;
    if m.pag != Some(p) {
        // lo que se eligió en los filtros se recuerda; lo demás se suelta
        *m = Mas { pag: Some(p), mundo_de: std::mem::take(&mut m.mundo_de), orden: std::mem::take(&mut m.orden), filtro: std::mem::take(&mut m.filtro), cat: std::mem::take(&mut m.cat), banco: m.banco.take(), ..Default::default() };
    }
    m.fallo.clear();
    let canal = match p {
        Pag::Servidores => "srv:list",
        Pag::Mundos => "worlds:all",
        Pag::Logros => "logros:get",
        Pag::Perfil => "perfil:get",
        Pag::Estadisticas => "stats:get",
        Pag::Skin => "skin:list",
        _ => return,
    };
    a.p.mas.d = Some(a.espera(move |c| ipc::atender(c, canal, &Value::Null)));
    if p == Pag::Servidores {
        comprobar(a);
    }
    if p == Pag::Skin && a.cuenta()["type"] == "microsoft" {
        a.p.mas.cuenta = Some(a.espera(|c| ipc::atender(c, "skin:current", &Value::Null)));
    }
}
/// Recoge lo pedido; `false` mientras no hay nada que enseñar.
fn listo(a: &mut App, ui: &mut Ui) -> bool {
    let m = &mut a.p.mas;
    if let Some(r) = m.d.as_mut().and_then(|e| e.tomar()) {
        m.d = None;
        match r {
            Ok(v) => m.v = v,
            Err(e) => m.fallo = e.msg,
        }
        al_llegar(a);
    }
    let m = &a.p.mas;
    if !m.fallo.is_empty() {
        let f = m.fallo.clone();
        texto(ui, &f, 13.0, ROJO, false);
        if boton(ui, "Reintentar") {
            cargar(a, a.pag);
        }
        return false;
    }
    if m.v.is_null() {
        cargando(ui, "Cargando…");
        return false;
    }
    true
}
fn al_llegar(a: &mut App) {
    match a.pag {
        Pag::Perfil => {
            let v = &a.p.mas.v;
            let (f, fina) = (s(v, "skin").to_string(), v["model"] == "slim");
            a.p.mas.cara = f.clone();
            a.p.mas.fig.poner(figura::leer(Path::new(&f)), fina);
        }
        Pag::Logros => if lista(&a.p.mas.v["list"]).iter().any(|x| x["got"] == true && x["seen"] == false) {
            a.orden("logros:seen", Value::Null);
        },
        Pag::Estadisticas => for x in a.p.mas.v["sessions"].as_array_mut().into_iter().flatten() {
            if let Some(d) = x["start"].as_u64().filter(|t| *t > 0).map(dia_de) {
                x["dia"] = json!([d.0, d.1, d.2]);
            }
        },
        Pag::Skin => {
            let m = &mut a.p.mas;
            let l = lista(&m.v["skins"]);
            if !l.iter().any(|x| x["id"] == *m.ver_skin) {
                m.ver_skin = s(&m.v, "sel").to_string();
                if m.ver_skin.is_empty() {
                    m.ver_skin = l.first().map_or(String::new(), |x| s(x, "id").into());
                }
            }
            vestir(m);
        }
        _ => {}
    }
}
/// Pone en el visor la skin elegida, o la de la cuenta si no hay ninguna guardada.
fn vestir(m: &mut Mas) {
    let x = lista(&m.v["skins"]).iter().find(|x| x["id"] == *m.ver_skin).map(|x| (s(x, "file").to_string(), x["model"] == "slim"))
        .or_else(|| m.mojang["skin"]["file"].as_str().map(|f| (f.to_string(), s(&m.mojang["skin"], "variant").eq_ignore_ascii_case("slim"))));
    match x {
        Some((f, fina)) => m.fig.poner(figura::leer(Path::new(&f)), fina),
        None => m.fig.poner(None, false),
    }
}

/// Casilla con un título pequeño y un dato grande.
pub fn dato_grande(ui: &mut Ui, w: f32, tit: &str, v: &str, sub: &str) {
    let (q, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
    ui.painter().rect(q, redondeo(14.0), panel(0.0), Stroke::new(1.0, tm().l), StrokeKind::Inside);
    let pon = |y: f32, x: &str, tam: f32, c: Color32, n: bool| {
        let mut j = rico(x, tam, c, n);
        j.wrap = egui::text::TextWrapping::truncate_at_width(w - 28.0);
        let g = ui.painter().layout_job(j);
        ui.painter().galley(pos2(q.left() + 14.0, q.top() + y), g, c);
    };
    pon(9.0, &t(tit), 11.5, tm().m, false);
    pon(26.0, v, 20.0, tm().tx, true);
    pon(58.0, sub, 11.5, tm().m, false);
}
pub fn en_columnas(ui: &mut Ui, n: usize, min: f32, sep: f32, alto: f32, mut f: impl FnMut(&mut Ui, usize, f32)) {
    let w = ui.available_width();
    let c = (((w + sep) / (min + sep)).floor().max(1.0) as usize).min(n.max(1));
    let ancho = (w - sep * (c - 1) as f32) / c as f32;
    let (q, _) = ui.allocate_exact_size(vec2(w, (n.div_ceil(c) as f32 * (alto + sep) - sep).max(0.0)), Sense::hover());
    for i in 0..n {
        let r = Rect::from_min_size(q.min + vec2((i % c) as f32 * (ancho + sep), (i / c) as f32 * (alto + sep)), vec2(ancho, alto));
        if ui.is_rect_visible(r) {
            ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(i), |ui| f(ui, i, ancho));
        }
    }
}
fn barra(ui: &Ui, q: Rect, k: f32, c: Color32) {
    ui.painter().rect_filled(q, 3.0, Color32::from_white_alpha(20));
    if k > 0.0 {
        ui.painter().rect_filled(Rect::from_min_size(q.min, vec2((q.width() * k.min(1.0)).max(4.0), q.height())), 3.0, c);
    }
}

// ---- Servidores ----
fn direccion(x: &Value) -> String {
    let p = x["port"].as_u64().or(s(x, "port").parse().ok()).filter(|p| *p != 25565 && *p > 0);
    p.map_or(s(x, "host").into(), |p| format!("{}:{p}", s(x, "host")))
}
fn comprobar(a: &mut App) {
    let mut l: Vec<Value> = nova_core::servidores::POPULARES.iter().map(|p| json!(p.host)).collect();
    l.extend(lista(&a.cfg["myServers"]).iter().map(|x| json!(direccion(x))));
    a.p.mas.srv = Some(a.espera(move |c| ipc::atender(c, "srv:status", &Value::Array(l)).unwrap_or_default()));
}
/// Entra con la instancia que ya vale para ese servidor, o crea una.
fn unirse(a: &mut App, x: &Value) {
    let mc = Some(s(x, "mc")).filter(|m| !m.is_empty()).unwrap_or(&a.sel.mc).to_string();
    let vale = |i: &&Value| i["mc"] == *mc && s(i, "ld") == "Vanilla" && i["novaPack"] != true && i["manual"] != true;
    let i = match a.inst.iter().find(vale) {
        Some(i) => i.clone(),
        None => match a.ya("inst:save", json!({"name": format!("Vanilla {mc}"), "mc": mc, "ld": "Vanilla", "type": "release"})) {
            Ok(i) => {
                a.leer_instancias();
                i
            }
            Err(e) => return a.flash(e.msg),
        },
    };
    let port = x["port"].as_u64().or(s(x, "port").parse().ok()).unwrap_or(25565);
    a.elige_inst(&i);
    a.ve(Pag::Inicio);
    a.lanzar_en(s(&i, "id"), json!({"server": {"name": x["name"], "host": x["host"], "port": port}}));
}
/// Devuelve `(unirse, quitar)`.
fn fila_servidor(a: &App, ui: &mut Ui, x: &Value, dir: &str, mio: bool) -> (bool, bool) {
    let e = &a.p.mas.estado[dir];
    let (c, st) = if e.is_null() {
        (tm().m, "Comprobando…".to_string())
    } else if e["online"] == true {
        let n = e["players"].as_u64().unwrap_or(0);
        (tm().ac, format!("{} {}{}", crate::catalogo::cantidad(n), t("jugando"), e["ping"].as_u64().map_or(String::new(), |p| format!(" · {p} ms"))))
    } else {
        (ROJO, "Sin respuesta".into())
    };
    let mas = lista(&x["tags"]).iter().filter_map(Value::as_str).map(t).chain([s(x, "mc").to_string()]).filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
    let (st, d) = (t(&st), if mio { String::new() } else { t(s(x, "desc")) });
    let l2 = if mas.is_empty() { dir.to_string() } else { format!("{dir} · {mas}") };
    let mut o = (false, false);
    Fila { alto: if d.is_empty() { 58.0 } else { 74.0 }, lado: 44.0, lineas: &[(s(x, "name"), 14.0, true), (&d, 12.0, false), (&l2, 11.5, false)], ..Default::default() }.ver(ui, |ui, q| {
        if !a.img.pintar(ui.painter(), q, s(e, "icon"), 10.0, Color32::WHITE) {
            inicial(ui.painter(), q, s(x, "name"), mezcla(tm().ac, tm().p2, 0.35));
        }
    }, |ui| {
        if mio && mini(ui, "Quitar", Tipo::Peligro) {
            o.1 = true;
        }
        o.0 = si(ui, !a.jugando, |ui| mini(ui, "Unirse", Tipo::Principal));
        dato(ui, &st, 12.0, tm().m, false);
        let (p, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(p.center(), 3.5, c);
    });
    o
}
pub fn servidores(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Servidores", "Los más populares. Pulsa Unirse y el launcher abre Minecraft y entra solo al servidor.");
    if let Some(v) = a.p.mas.srv.as_mut().and_then(|e| e.tomar()) {
        a.p.mas.srv = None;
        a.p.mas.estado = v;
    }
    let mut entra = None;
    texto(ui, "Mis servidores", 15.0, tm().tx, true);
    suave(ui, "Añade el tuyo con su dirección: sale con ping y jugadores, y también en la lista de servidores dentro de Minecraft.");
    let mut anade = false;
    ui.horizontal_wrapped(|ui| {
        campo_de(ui, "sn", &mut a.p.mas.nuevo.0, "Nombre (opcional)", 190.0, 40, false);
        let r = campo_de(ui, "sh", &mut a.p.mas.nuevo.1, "Dirección, ej. play.miservidor.net o 1.2.3.4:25566", 340.0, 260, false);
        anade = boton(ui, "Añadir") || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if mini(ui, "Actualizar", Tipo::Normal) {
            a.p.mas.estado = Value::Null;
            comprobar(a);
        }
    });
    let mut mios = lista(&a.cfg["myServers"]).to_vec();
    if anade {
        let (n, h) = (a.p.mas.nuevo.0.trim().to_string(), a.p.mas.nuevo.1.trim().to_string());
        match nova_core::servidores::partir(&h) {
            None => a.flash("Esa dirección no es válida. Ejemplo: play.miservidor.net o 1.2.3.4:25566"),
            Some((host, port)) if mios.iter().any(|x| direccion(x) == direccion(&json!({"host": host, "port": port}))) => a.flash("Ese servidor ya está en tu lista"),
            Some((host, port)) => {
                mios.push(json!({"name": if n.is_empty() { &host } else { &n }, "host": host, "port": port}));
                a.guarda(json!({"myServers": mios}));
                a.p.mas.nuevo = Default::default();
                comprobar(a);
            }
        }
    }
    let mut quita = None;
    for (k, x) in mios.iter().enumerate() {
        let r = ui.push_id(("mio", k), |ui| fila_servidor(a, ui, x, &direccion(x), true)).inner;
        if r.0 {
            entra = Some(x.clone());
        }
        if r.1 {
            quita = Some(k);
        }
    }
    if let Some(k) = quita {
        a.pregunta(format!("¿Quitar «{}» de tus servidores?", s(&mios[k], "name")), move |a| {
            let mut l = lista(&a.cfg["myServers"]).to_vec();
            if k < l.len() {
                l.remove(k);
                a.guarda(json!({"myServers": l}));
            }
        });
    }
    ui.add_space(8.0);
    texto(ui, "Populares", 15.0, tm().tx, true);
    if !listo(a, ui) {
        return;
    }
    let l = lista(&a.p.mas.v).to_vec();
    virtuales(ui, l.len(), 74.0, 8.0, |ui, k| if fila_servidor(a, ui, &l[k], s(&l[k], "host"), false).0 {
        entra = Some(l[k].clone());
    });
    if let Some(x) = entra {
        unirse(a, &x);
    }
}

// ---- Mundos ----
fn modo(m: &str) -> &'static str {
    match m { "creative" | "1" => "Creativo", "adventure" | "2" => "Aventura", "spectator" | "3" => "Espectador", "hardcore" => "Extremo", _ => "Supervivencia" }
}
pub fn mundos(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Mundos", "Todos tus mundos de todas las instancias en un solo sitio.");
    ui.horizontal_wrapped(|ui| {
        campo(ui, "mq", &mut a.p.mas.q, "Buscar mundo o instancia…", 260.0);
        let l: Vec<(String, String)> = std::iter::once((String::new(), t("Todas las instancias"))).chain(a.inst.iter().map(|i| (s(i, "id").into(), s(i, "name").into()))).collect();
        selector(ui, "mi", &mut a.p.mas.mundo_de, &l, 220.0);
        let o = if a.p.mas.orden.is_empty() { "last".to_string() } else { a.p.mas.orden.clone() };
        if let Some(k) = chips(ui, [("last", "Última partida".to_string(), true), ("name", "Nombre".to_string(), true)], &o) {
            a.p.mas.orden = k;
        }
        if mini(ui, "Actualizar", Tipo::Normal) {
            cargar(a, Pag::Mundos);
        }
        if !a.p.mas.mundo_de.is_empty() && mini(ui, "Importar mapa…", Tipo::Normal) {
            a.pide("worlds:import", json!({"id": a.p.mas.mundo_de}), |a, r| match r {
                Ok(r) if r["canceled"] != true => {
                    a.flash(format!("{} {}", t("Mundos importados:"), lista(&r["names"]).len()));
                    cargar(a, a.pag);
                }
                Err(e) => a.flash(e.msg),
                _ => {}
            });
        }
    });
    if !listo(a, ui) {
        return;
    }
    let m = &a.p.mas;
    let q = m.q.trim().to_lowercase();
    let mut l: Vec<Value> = lista(&m.v).iter().filter(|w| (m.mundo_de.is_empty() || w["inst"] == *m.mundo_de) && (q.is_empty() || s(w, "name").to_lowercase().contains(&q) || s(w, "instName").to_lowercase().contains(&q))).cloned().collect();
    if m.orden == "name" {
        l.sort_by_key(|w| s(w, "name").to_lowercase());
    }
    if l.is_empty() {
        suave(ui, if lista(&m.v).is_empty() { "Todavía no tienes mundos. Crea uno dentro de Minecraft y aparecerá aquí." } else { "Ningún mundo coincide." });
        return;
    }
    let n = if l.len() == 1 { t("1 mundo") } else { format!("{} {}", l.len(), t("mundos")) };
    dato(ui, &n, 12.0, tm().m, false);
    let (haciendo, jugando) = (m.haciendo.clone(), a.jugando);
    let mut que: Option<(&str, Value)> = None;
    virtuales(ui, l.len(), 66.0, 8.0, |ui, k| {
        let w = &l[k];
        let clave = format!("{}/{}", s(w, "inst"), s(w, "folder"));
        let mo = w["mode"].as_u64().map_or_else(|| s(w, "mode").to_string(), |n| n.to_string());
        let d = [s(w, "instName").to_string(), format!("Minecraft {}", Some(s(w, "ver")).filter(|v| !v.is_empty()).unwrap_or(s(w, "mc"))), t(modo(&mo)), fecha(w["last"].as_u64().unwrap_or(0))].join(" · ");
        let icono = if s(w, "icon").is_empty() { String::new() } else { format!("file:{}", s(w, "icon")) };
        ui.push_id(&clave, |ui| Fila { alto: 66.0, lado: 44.0, lineas: &[(s(w, "name"), 14.0, true), (&d, 12.0, false)], ..Default::default() }.ver(ui, |ui, q| if !a.img.pintar(ui.painter(), q, &icono, 10.0, Color32::WHITE) {
            cuadro_en(ui, q, "globe", tm().ac);
        }, |ui| {
            if haciendo.as_deref() == Some(&clave) {
                return cargando(ui, "Copiando…");
            }
            if mini(ui, "Borrar", Tipo::Peligro) {
                que = Some(("del", w.clone()));
            }
            if mini(ui, "Abrir carpeta", Tipo::Normal) {
                que = Some(("dir", w.clone()));
            }
            if mini(ui, "Copia de seguridad", Tipo::Normal) {
                que = Some(("bk", w.clone()));
            }
            if mini(ui, "Copiar a…", Tipo::Normal) {
                que = Some(("cp", w.clone()));
            }
            let qp = w["qp"] == true;
            let ay = if qp { String::new() } else { t("Esta versión no puede entrar directo a un mundo") };
            let r = ui.add_enabled_ui(qp && !jugando, |ui| mini_r(ui, "Jugar", Tipo::Principal)).inner;
            let r = if ay.is_empty() { r } else { r.on_disabled_hover_text(ay) };
            if r.clicked() {
                que = Some(("play", w.clone()));
            }
        }));
    });
    let Some((k, w)) = que else { return };
    let (id, f) = (s(&w, "inst").to_string(), s(&w, "folder").to_string());
    let d = json!({"id": id, "world": f});
    match k {
        "play" => {
            if let Some(i) = a.instancia(&id).cloned() {
                a.elige_inst(&i);
            }
            a.ve(Pag::Inicio);
            a.lanzar(&id, &f);
        }
        "dir" => a.orden("worlds:open", d),
        "cp" => a.abre(mv::CopiarMundo::nueva(w)),
        "bk" => {
            a.p.mas.haciendo = Some(format!("{id}/{f}"));
            a.pide("worlds:backup", d, |a, r| {
                a.p.mas.haciendo = None;
                a.flash(match r { Ok(_) => "Copia del mundo guardada ✓ Está en las copias de seguridad de la instancia".into(), Err(e) => e.msg });
            });
        }
        _ => a.pregunta(format!("¿Mover el mundo «{}» a la papelera?", s(&w, "name")), move |a| a.pide("worlds:trash", d, |a, r| {
            a.flash(match r { Ok(_) => "Mundo movido a la papelera".into(), Err(e) => e.msg });
            a.leer_instancias();
            if a.pag == Pag::Mundos {
                cargar(a, Pag::Mundos);
            }
        })),
    }
}

// ---- Logros ----
fn icono_logro(x: &Value) -> &'static str {
    if x["secret"] == true && x["got"] != true {
        return "lock";
    }
    match s(x, "cat") { "jugar" => "play", "inst" => "box", "mods" => "puzzle", "online" => "server", "media" => "camera", "estilo" => "palette", "cuidado" => "gear", "mc" => "globe", _ => "trophy" }
}
fn tarjeta_logro(ui: &mut Ui, x: &Value, w: f32) {
    let (g, c, got) = (tm(), color_nivel(s(x, "tier")), x["got"] == true);
    let q = ui.max_rect();
    ui.painter().rect(q, redondeo(14.0), panel(0.0), Stroke::new(1.0, if got { c.gamma_multiply(0.6) } else { g.l }), StrokeKind::Inside);
    cuadro_en(ui, Rect::from_min_size(q.min + vec2(12.0, 14.0), vec2(40.0, 40.0)), icono_logro(x), if got { c } else { g.m });
    let pon = |y: f32, v: &str, tam: f32, co: Color32, n: bool, filas: usize| {
        let mut j = rico(v, tam, co, n);
        j.wrap = egui::text::TextWrapping { max_width: w - 76.0, max_rows: filas, ..Default::default() };
        let l = ui.painter().layout_job(j);
        ui.painter().galley(pos2(q.left() + 64.0, q.top() + y), l, co);
    };
    pon(10.0, &t(s(x, "name")), 13.5, if got { g.tx } else { g.m }, true, 1);
    pon(29.0, &t(s(x, "desc")), 12.0, g.m, false, 2);
    let (have, goal) = (x["have"].as_f64().unwrap_or(0.0), x["goal"].as_f64().unwrap_or(0.0));
    let y = q.bottom() - 24.0;
    let pie = if got { format!("{} · {}", t(nivel(s(x, "tier"))), fecha(x["t"].as_u64().unwrap_or(0))) } else { format!("{} · {} {}", t(nivel(s(x, "tier"))), x["pts"], t("puntos")) };
    if !got && goal > 1.0 {
        let l = ui.painter().text(pos2(q.right() - 12.0, y + 7.0), Align2::RIGHT_CENTER, format!("{}/{goal}", have.floor()), FontId::proportional(11.0), g.m);
        barra(ui, Rect::from_min_max(pos2(q.left() + 200.0, y + 4.5), pos2((l.left() - 8.0).max(q.left() + 210.0), y + 9.5)), (have / goal) as f32, c);
    }
    pon(q.height() - 24.0, &pie, 11.5, c, false, 1);
    let r = ui.interact(q, ui.scope_id().with("l"), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}: {}. {pie}", t(s(x, "name")), t(s(x, "desc")))));
}
pub fn logros(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Logros", "Consíguelos jugando y usando el launcher. Al desbloquear uno también te avisa dentro del juego.");
    if !listo(a, ui) {
        return;
    }
    let (g, m) = (tm(), &mut a.p.mas);
    let v = &m.v;
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    tarjeta(ui, |ui| ui.horizontal(|ui| {
        let (q, _) = ui.allocate_exact_size(vec2(76.0, 76.0), Sense::hover());
        let k = n("got") as f32 / n("total").max(1) as f32;
        let arco = |k: f32| (0..=48).map(|i| { let a = (i as f32 / 48.0 * k - 0.25) * std::f32::consts::TAU; q.center() + vec2(a.cos(), a.sin()) * 33.0 }).collect::<Vec<_>>();
        ui.painter().add(egui::Shape::line(arco(1.0), Stroke::new(6.0, Color32::from_white_alpha(20))));
        if k > 0.0 {
            ui.painter().add(egui::Shape::line(arco(k), Stroke::new(6.0, g.ac)));
        }
        ui.painter().text(q.center(), Align2::CENTER_CENTER, format!("{:.0}%", (k * 100.0).floor()), FontId::new(17.0, negrita()), g.tx);
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            texto(ui, &format!("{} de {} logros", n("got"), n("total")), 17.0, g.tx, true);
            texto(ui, &format!("{} de {} puntos", n("pts"), n("ptsTotal")), 12.5, g.m, false);
            texto(ui, &format!("{} de {} avances de Minecraft", n("mcGot"), n("mcTotal")), 12.5, g.m, false);
        });
    }));
    let todos = lista(&v["list"]);
    if let Some(p) = todos.iter().find(|x| x["tier"] == "p" && x["bonus"] != true) {
        let r = ui.available_width();
        ui.allocate_ui(vec2(r, 92.0), |ui| {
            ui.set_min_size(vec2(r, 92.0));
            tarjeta_logro(ui, p, r);
        });
    }
    let f = if m.filtro.is_empty() { "all".to_string() } else { m.filtro.clone() };
    if let Some(k) = chips(ui, [("all", "Todos".to_string(), true), ("got", "Conseguidos".to_string(), true), ("no", "Pendientes".to_string(), true)], &f) {
        m.filtro = k;
    }
    if let Some(k) = chips(ui, std::iter::once(("", "Todos".to_string(), true)).chain(CATEGORIAS.iter().map(|c| (c.0, c.1.to_string(), true))).chain([("mc", "Minecraft".to_string(), true)]), &m.cat) {
        m.cat = k;
    }
    if m.cat == "mc" {
        suave(ui, "Solo cuentan los avances que consigas en mundos de un jugador de instancias con el menú de Nova (Vanilla o Fabric, 1.20 o superior). Minecraft los guarda en el disco al autoguardar o al salir del mundo, así que el aviso puede tardar un poco. No cuentan para el platino.");
    }
    let mut l: Vec<&Value> = todos.iter().filter(|x| (x["tier"] != "p" || x["bonus"] == true) && (if m.cat.is_empty() { x["bonus"] != true } else { x["cat"] == *m.cat }) && match m.filtro.as_str() { "got" => x["got"] == true, "no" => x["got"] != true, _ => true }).collect();
    let num = |x: &Value, k: &str| x[k].as_u64().unwrap_or(0);
    if m.filtro == "got" {
        l.sort_by_key(|x| std::cmp::Reverse(num(x, "t")));
    } else {
        l.sort_by_key(|x| (x["got"] == true, std::cmp::Reverse(num(x, "pct"))));
    }
    if l.is_empty() {
        suave(ui, "No hay logros con este filtro.");
    }
    en_columnas(ui, l.len(), 290.0, 10.0, 96.0, |ui, i, w| tarjeta_logro(ui, l[i], w));
}

// ---- Perfil ----
pub fn perfil(a: &mut App, ui: &mut Ui) {
    let mut comparte = false;
    ui.horizontal_top(|ui| {
        let w = ui.available_width() - 130.0;
        ui.allocate_ui_with_layout(vec2(w, 50.0), Layout::top_down(Align::Min), |ui| titulo(ui, "Perfil", "Tu cuenta activa: skin, horas y logros. Funciona igual sin conexión."));
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| comparte = boton(ui, "Compartir"));
    });
    if !listo(a, ui) {
        return;
    }
    let v = a.p.mas.v.clone();
    let g = tm();
    let ms = v["type"] == "microsoft";
    let total = ui.available_width();
    let mut elige = false;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.allocate_ui_with_layout(vec2(250.0, 0.0), Layout::top_down(Align::Center), |ui| {
            ui.set_width(250.0);
            tarjeta(ui, |ui| ui.vertical_centered(|ui| {
                if a.p.mas.fig.hay() {
                    let animar = a.cfg["rmotion"] != true;
                    a.p.mas.fig.ver(ui, vec2(200.0, 300.0), animar);
                } else {
                    let (q, _) = ui.allocate_exact_size(vec2(200.0, 200.0), Sense::hover());
                    inicial(ui.painter(), Rect::from_center_size(q.center(), vec2(96.0, 96.0)), s(&v, "name"), g.ac);
                    suave(ui, "Esta cuenta aún no tiene una skin guardada: elígela en la pestaña Skin");
                }
                dato(ui, s(&v, "name"), 18.0, g.tx, true);
                suave(ui, if ms { "Cuenta de Microsoft" } else { "Cuenta sin conexión" });
            }));
        });
        ui.allocate_ui_with_layout(vec2(total - 266.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(total - 266.0);
            let n = v["sessions"].as_u64().unwrap_or(0);
            let nada = t("Aún no hay partidas");
            let par = |k: &str| if v[k].is_null() { (nada.clone(), String::new()) } else { (if k == "ver" { format!("Minecraft {}", s(&v[k], "name")) } else { s(&v[k], "name").to_string() }, horas(v[k]["ms"].as_u64().unwrap_or(0))) };
            let (i, w) = (par("inst"), par("ver"));
            let l = [("Horas totales", horas(v["ms"].as_u64().unwrap_or(0)), if n == 0 { nada.clone() } else { format!("{n} {}", t(if n == 1 { "partida" } else { "partidas" })) }), ("Logros", format!("{}/{}", v["got"], v["total"]), String::new()), ("Instancia más jugada", i.0, i.1), ("Versión más jugada", w.0, w.1)];
            en_columnas(ui, 4, 260.0, 10.0, 84.0, |ui, k, w| dato_grande(ui, w, l[k].0, &l[k].1, &l[k].2));
            let c = if v["plat"] == true { color_nivel("p") } else { g.m };
            fila(ui, if v["plat"] == true { c.gamma_multiply(0.6) } else { g.l }, |ui| ui.horizontal(|ui| {
                cuadro(ui, "trophy", c, 40.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    texto(ui, if v["plat"] == true { "Platino conseguido" } else { "Platino pendiente" }, 14.0, g.tx, true);
                    suave(ui, "Consigue todos los logros del launcher");
                });
            }));
            ui.horizontal(|ui| {
                texto(ui, "Mis logros favoritos", 15.0, g.tx, true);
                elige = mini(ui, "Elegir", Tipo::Normal);
            });
            let fav = lista(&v["favs"]).to_vec();
            let vacio = json!({"name": "Sin elegir", "desc": "Elige un logro favorito", "cat": "", "tier": ""});
            en_columnas(ui, 3, 210.0, 10.0, 96.0, |ui, k, w| match fav.get(k) {
                Some(x) => tarjeta_logro(ui, x, w),
                None => {
                    let q = ui.max_rect();
                    ui.painter().rect(q, redondeo(14.0), panel(0.0), Stroke::new(1.0, g.l), StrokeKind::Inside);
                    ui.painter().text(q.center() - vec2(0.0, 9.0), Align2::CENTER_CENTER, t(s(&vacio, "name")), FontId::new(13.0, negrita()), g.m);
                    ui.painter().text(q.center() + vec2(0.0, 9.0), Align2::CENTER_CENTER, t(s(&vacio, "desc")), FontId::proportional(12.0), g.m);
                }
            });
        });
    });
    if elige {
        a.abre(mv::Favoritos::nueva(&v));
    }
    if comparte {
        compartir_perfil(a, &v);
    }
}
pub fn compartir_perfil(a: &mut App, v: &Value) {
    let cara = a.p.mas.fig.cara().map(|i| egui::ColorImage::from_rgba_unmultiplied([8, 8], &i));
    let (ac, v) = (tm().ac, v.clone());
    let tex = std::cell::RefCell::new(None);
    lamina::copiar(a, move |ctx, p| {
        let q = Rect::from_min_size(pos2(80.0, 230.0), vec2(240.0, 240.0));
        match &cara {
            Some(i) => {
                let mut x = tex.borrow_mut();
                let h: &mut egui::TextureHandle = x.get_or_insert_with(|| ctx.load_texture("cara", i.clone(), egui::TextureOptions::NEAREST));
                p.image(h.id(), q, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => inicial(p, q, s(&v, "name"), ac),
        }
        lamina::letra(p, pos2(350.0, 345.0), 76.0, Color32::WHITE, true, s(&v, "name"), 650.0);
        lamina::letra(p, pos2(352.0, 410.0), 34.0, lamina::GRIS, false, &t(if v["type"] == "microsoft" { "Cuenta de Microsoft" } else { "Cuenta sin conexión" }), 640.0);
        let h = |k: &str| v[k]["ms"].as_u64().map_or(String::new(), horas);
        let n = |k: &str| v[k]["name"].as_str().unwrap_or("—").to_string();
        for (k, (l, x, z)) in [("Horas totales", horas(v["ms"].as_u64().unwrap_or(0)), String::new()), ("Logros", format!("{}/{}", v["got"], v["total"]), String::new()), ("Instancia más jugada", n("inst"), h("inst")), ("Versión más jugada", n("ver"), h("ver"))].into_iter().enumerate() {
            lamina::caja(p, Rect::from_min_size(pos2(80.0 + (k % 2) as f32 * 470.0, 520.0 + (k / 2) as f32 * 210.0), vec2(450.0, 190.0)), 50.0, l, &x, &z);
        }
        let (q, c) = (Rect::from_min_size(pos2(80.0, 950.0), vec2(920.0, 120.0)), if v["plat"] == true { color_nivel("p") } else { lamina::GRIS });
        p.rect_filled(q, 28.0, c.gamma_multiply(0.16));
        lamina::borde(p, q, c.gamma_multiply(0.7));
        crate::icono::pintar(p, pos2(150.0, 1010.0), 60.0, "trophy", c);
        lamina::letra(p, pos2(210.0, 1024.0), 42.0, Color32::WHITE, true, &t(if v["plat"] == true { "Platino conseguido" } else { "Platino pendiente" }), 760.0);
        for (k, x) in lista(&v["favs"]).iter().take(3).enumerate() {
            let q = Rect::from_min_size(pos2(80.0 + k as f32 * 310.0, 1095.0), vec2(300.0, 120.0));
            p.rect_filled(q, 24.0, Color32::from_white_alpha(18));
            crate::icono::pintar(p, q.left_center() + vec2(46.0, 0.0), 44.0, icono_logro(x), color_nivel(s(x, "tier")));
            lamina::letra(p, q.min + vec2(82.0, 56.0), 25.0, Color32::WHITE, true, &t(s(x, "name")), 206.0);
            lamina::letra(p, q.min + vec2(82.0, 92.0), 22.0, color_nivel(s(x, "tier")), false, &t(nivel(s(x, "tier"))), 206.0);
        }
    });
}

// ---- Estadísticas ----
/// Año, mes y día de aquí (no UTC) de un momento.
fn dia_de(ms: u64) -> (i64, u32, u32) {
    let h = sistema::hora_de(ms);
    (h.0 as i64, h.1 as u32, h.2 as u32)
}
/// El de una partida: se calcula una vez, al llegar.
fn dia_partida(x: &Value) -> Option<(i64, u32, u32)> {
    let d = &x["dia"];
    Some((d[0].as_i64()?, d[1].as_u64()? as u32, d[2].as_u64()? as u32))
}
fn dias(a: i64, m: u32, d: u32) -> i64 {
    sistema::dia(a, m as i64, d as i64)
}
struct Cubo {
    n: String,
    ms: u64,
}
/// Las últimas ocho semanas, los meses de un año o los días de un mes.
fn cubos(per: &str, l: &[&Value], hoy: (i64, u32, u32)) -> Vec<Cubo> {
    let ms = |x: &Value| x["ms"].as_u64().unwrap_or(0);
    let sumar = |f: &dyn Fn((i64, u32, u32)) -> bool| l.iter().filter(|x| dia_partida(x).is_some_and(f)).map(|x| ms(x)).sum::<u64>();
    match per.split_once('-') {
        Some((a, m)) => {
            let (a, m) = (a.parse().unwrap_or(2000), m.parse::<u32>().unwrap_or(1));
            let n = (if m == 12 { dias(a + 1, 1, 1) } else { dias(a, m + 1, 1) } - dias(a, m, 1)) as u32;
            (1..=n).map(|d| Cubo { n: if d % 5 == 1 && d + 2 < n || d == n { d.to_string() } else { String::new() }, ms: sumar(&|x| x == (a, m, d)) }).collect()
        }
        None if per.len() == 4 => {
            let a: i64 = per.parse().unwrap_or(2000);
            (1..=12).map(|m| Cubo { n: m.to_string(), ms: sumar(&|x| (x.0, x.1) == (a, m)) }).collect()
        }
        None => {
            // el día 0 de la cuenta fue jueves
            let h = dias(hoy.0, hoy.1, hoy.2);
            let lunes = h - (h + 3).rem_euclid(7);
            (0..8).rev().map(|k| {
                let i = lunes - k * 7;
                let d = dia_de((i * 86_400_000 + 43_200_000) as u64);
                Cubo { n: format!("{}/{}", d.2, d.1), ms: sumar(&|x| (i..i + 7).contains(&dias(x.0, x.1, x.2))) }
            }).collect()
        }
    }
}
fn cinco(l: &[&Value], f: impl Fn(&Value) -> Option<String>) -> Vec<(String, u64)> {
    let mut m: Vec<(String, u64)> = vec![];
    for x in l {
        let (Some(k), ms) = (f(x).filter(|k| !k.is_empty()), x["ms"].as_u64().unwrap_or(0)) else { continue };
        match m.iter_mut().find(|y| y.0 == k) { Some(y) => y.1 += ms, None => m.push((k, ms)) }
    }
    m.sort_by_key(|x| std::cmp::Reverse(x.1));
    m.truncate(5);
    m
}
fn nombre_periodo(p: &str) -> String {
    match p.split_once('-') { Some((a, m)) => format!("{m}/{a}"), None if p.is_empty() => t("Todo el tiempo"), None => p.into() }
}
fn grafica(ui: &mut Ui, l: &[Cubo]) {
    let g = tm();
    let (q, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
    let z = Rect::from_min_max(q.min + vec2(38.0, 8.0), q.max - vec2(4.0, 24.0));
    let max = l.iter().map(|c| c.ms).max().unwrap_or(0) as f32 / 3_600_000.0;
    let tope = if max < 1.0 { 1.0 } else if max < 2.0 { (max * 2.0).ceil() / 2.0 } else { max.ceil() };
    for f in [0.0, 0.5, 1.0] {
        let y = z.bottom() - f * z.height();
        ui.painter().hline(z.x_range(), y, Stroke::new(1.0, g.l));
        ui.painter().text(pos2(z.left() - 8.0, y), Align2::RIGHT_CENTER, format!("{}", tope * f).replace('.', ","), FontId::proportional(10.5), g.m);
    }
    let paso = z.width() / l.len().max(1) as f32;
    for (i, c) in l.iter().enumerate() {
        let w = (paso - if l.len() > 12 { 3.0 } else { 14.0 }).clamp(3.0, 46.0);
        let x = z.left() + paso * (i as f32 + 0.5);
        let col = Rect::from_min_max(pos2(x - paso / 2.0, z.top()), pos2(x + paso / 2.0, z.bottom()));
        let r = ui.interact(col, ui.scope_id().with(("b", i)), Sense::hover());
        if c.ms > 0 {
            let h = (c.ms as f32 / 3_600_000.0 / tope * z.height()).max(3.0);
            ui.painter().rect_filled(Rect::from_min_max(pos2(x - w / 2.0, z.bottom() - h), pos2(x + w / 2.0, z.bottom())), egui::CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, if r.hovered() { mezcla(Color32::WHITE, g.ac, 0.2) } else { g.ac });
        }
        if !c.n.is_empty() {
            ui.painter().text(pos2(x, z.bottom() + 13.0), Align2::CENTER_CENTER, &c.n, FontId::proportional(10.5), g.m);
        }
        r.on_hover_text(format!("{} · {}", if c.n.is_empty() { (i + 1).to_string() } else { c.n.clone() }, horas(c.ms)));
    }
}
fn ranking(ui: &mut Ui, w: f32, tit: &str, l: &[(String, u64)], nada: &str) {
    let g = tm();
    let q = ui.max_rect();
    ui.painter().rect(q, redondeo(16.0), panel(0.0), Stroke::new(1.0, g.l), StrokeKind::Inside);
    ui.scope_builder(UiBuilder::new().max_rect(q.shrink(14.0)), |ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        texto(ui, tit, 14.0, g.tx, true);
        if l.is_empty() {
            suave(ui, nada);
        }
        let max = l.first().map_or(1, |x| x.1.max(1));
        for (n, ms) in l {
            let (r, _) = ui.allocate_exact_size(vec2(w - 28.0, 28.0), Sense::hover());
            let h = ui.painter().text(r.right_top(), Align2::RIGHT_TOP, horas(*ms), FontId::proportional(12.0), g.m);
            let mut j = rico(n, 12.5, g.tx, false);
            j.wrap = egui::text::TextWrapping::truncate_at_width(h.left() - r.left() - 10.0);
            let gl = ui.painter().layout_job(j);
            ui.painter().galley(r.min, gl, g.tx);
            barra(ui, Rect::from_min_size(pos2(r.left(), r.bottom() - 6.0), vec2(r.width(), 5.0)), *ms as f32 / max as f32, g.ac);
        }
    });
}
pub fn estadisticas(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Estadísticas", "Tu tiempo de juego: por semana, por instancia, por versión y por servidor.");
    if !listo(a, ui) {
        return;
    }
    let v = std::mem::take(&mut a.p.mas.v);
    let ses = lista(&v["sessions"]);
    let mut pers: Vec<String> = vec![];
    for x in ses {
        if let Some(d) = dia_partida(x) {
            for p in [format!("{:04}", d.0), format!("{:04}-{:02}", d.0, d.1)] {
                if !pers.contains(&p) {
                    pers.push(p);
                }
            }
        }
    }
    pers.sort_by(|a, b| a.len().cmp(&b.len()).then(b.cmp(a)));
    let mut comparte = false;
    ui.horizontal_wrapped(|ui| {
        let l: Vec<_> = std::iter::once(String::new()).chain(pers).map(|p| (p.clone(), nombre_periodo(&p))).collect();
        selector(ui, "per", &mut a.p.mas.periodo, &l, 190.0);
        comparte = boton(ui, "Compartir");
    });
    let per = a.p.mas.periodo.clone();
    let en = |x: &&Value| per.is_empty() || dia_partida(x).is_some_and(|d| if per.len() == 4 { format!("{:04}", d.0) == per } else { format!("{:04}-{:02}", d.0, d.1) == per });
    let l: Vec<&Value> = ses.iter().filter(en).collect();
    // lo jugado antes de que se apuntaran las fechas solo cuenta en «Todo el tiempo»
    let todo: Vec<&Value> = l.iter().copied().chain(lista(&v["before"]).iter().filter(|_| per.is_empty())).collect();
    let total: u64 = todo.iter().filter_map(|x| x["ms"].as_u64()).sum();
    let tres = [("Tiempo jugado", horas(total)), ("Partidas", l.len().to_string()), ("Capturas", v["shots"].as_u64().unwrap_or(0).to_string())];
    en_columnas(ui, 3, 180.0, 10.0, 84.0, |ui, k, w| dato_grande(ui, w, tres[k].0, &tres[k].1, ""));
    tarjeta(ui, |ui| {
        ui.horizontal(|ui| {
            texto(ui, "Horas jugadas", 14.0, tm().tx, true);
            suave(ui, if per.is_empty() { "Últimas 8 semanas" } else if per.len() == 4 { "Por mes" } else { "Por día" });
        });
        if l.is_empty() {
            suave(ui, "Aún no hay partidas con fecha. Juega y aparecerán aquí.");
        } else {
            let h = sistema::hora();
            grafica(ui, &cubos(&per, &l, (h.0 as i64, h.1 as u32, h.2 as u32)));
        }
    });
    let ti = cinco(&todo, |x| Some(s(x, "name").into()));
    let tv = cinco(&todo, |x| Some(s(x, "mc")).filter(|m| !m.is_empty()).map(|m| format!("Minecraft {m} · {}", Some(s(x, "ld")).filter(|l| !l.is_empty()).unwrap_or("Vanilla"))));
    let ts = cinco(&l, |x| Some(s(x, "server").into()));
    let tres = [("Instancias", &ti, "Sin datos todavía"), ("Versiones", &tv, "Sin datos todavía"), ("Servidores", &ts, "Aún no has entrado a ningún servidor desde el launcher")];
    en_columnas(ui, 3, 250.0, 10.0, 210.0, |ui, k, w| ranking(ui, w, tres[k].0, tres[k].1, tres[k].2));
    if comparte {
        let (ac, h, p) = (tm().ac, horas(total), nombre_periodo(&per));
        let (i, sv) = (ti.first().cloned(), ts.first().cloned());
        lamina::copiar(a, move |_, q| {
            lamina::letra(q, pos2(80.0, 330.0), 38.0, lamina::GRIS, false, &p, 900.0);
            lamina::letra(q, pos2(76.0, 530.0), 180.0, Color32::WHITE, true, &h, 930.0);
            lamina::letra(q, pos2(80.0, 610.0), 40.0, ac, true, &t("de Minecraft jugadas"), 900.0);
            for (k, (l, x)) in [("Instancia más jugada", &i), ("Servidor más visitado", &sv)].into_iter().enumerate() {
                let (n, ms) = x.as_ref().map_or(("—".to_string(), String::new()), |x| (x.0.clone(), horas(x.1)));
                lamina::caja(q, Rect::from_min_size(pos2(80.0, 700.0 + k as f32 * 240.0), vec2(920.0, 210.0)), 56.0, l, &n, &ms);
            }
        });
    }
    a.p.mas.v = v;
}

// ---- Skin ----
pub fn skin(a: &mut App, ui: &mut Ui) {
    let ms = a.cuenta()["type"] == "microsoft";
    titulo(ui, "Skin", if ms { "Cuenta de Microsoft: la skin y la capa que elijas cambian en tu cuenta de Minecraft (la ven todos los jugadores) y tú la ves al instante en el juego." } else { "Cuenta sin conexión: la skin que elijas solo la verás tú (los demás jugadores no la ven). Para que todos la vean hace falta una cuenta de Microsoft." });
    if let Some(r) = a.p.mas.cuenta.as_mut().and_then(|e| e.tomar()) {
        a.p.mas.cuenta = None;
        match r {
            Ok(v) => {
                a.p.mas.capa = lista(&v["capes"]).iter().find(|c| c["active"] == true).map_or(String::new(), |c| s(c, "id").into());
                a.p.mas.mojang = v;
                poner_capa(a);
                if a.p.mas.ver_skin.is_empty() {
                    vestir(&mut a.p.mas);
                }
            }
            Err(e) => a.flash(e.msg),
        }
    }
    if !listo(a, ui) {
        return;
    }
    let (l, sel) = (lista(&a.p.mas.v["skins"]).to_vec(), s(&a.p.mas.v, "sel").to_string());
    let ver = l.iter().find(|x| x["id"] == *a.p.mas.ver_skin).cloned();
    let total = ui.available_width();
    let mut que: Option<(&str, Value)> = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.allocate_ui_with_layout(vec2(270.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(270.0);
            tarjeta(ui, |ui| {
                ui.vertical_centered(|ui| if a.p.mas.fig.hay() {
                    let animar = a.cfg["rmotion"] != true;
                    a.p.mas.fig.ver(ui, vec2(220.0, 320.0), animar);
                } else {
                    let (q, _) = ui.allocate_exact_size(vec2(220.0, 200.0), Sense::hover());
                    cuadro_en(ui, Rect::from_center_size(q.center(), vec2(72.0, 72.0)), "skin", tm().ac);
                });
                let mut anda = !a.p.mas.fig.quieta;
                if a.p.mas.fig.hay() && casilla(ui, &mut anda, "Girar y caminar") {
                    a.p.mas.fig.quieta = !anda;
                }
                if let Some(x) = &ver {
                    dato(ui, s(x, "name"), 15.0, tm().tx, true);
                    if let Some(k) = chips(ui, [("classic", "Clásica".to_string(), true), ("slim", "Fina".to_string(), true)], s(x, "model")) {
                        que = Some(("model", json!({"id": x["id"], "model": k})));
                    }
                    ui.horizontal_wrapped(|ui| {
                        let uso = x["id"] == *sel;
                        if si(ui, a.p.mas.haciendo.is_none() && (!uso || ms), |ui| principal(ui, if ms { "Aplicar a mi cuenta" } else if uso { "En uso" } else { "Usar esta skin" })) {
                            que = Some(("use", x.clone()));
                        }
                        if !sel.is_empty() && mini(ui, "No usar ninguna", Tipo::Normal) {
                            que = Some(("unset", Value::Null));
                        }
                        if mini(ui, "Editar nombre", Tipo::Normal) {
                            que = Some(("name", x.clone()));
                        }
                        if mini(ui, "Cambiar PNG", Tipo::Normal) {
                            que = Some(("png", x.clone()));
                        }
                    });
                }
            });
        });
        ui.allocate_ui_with_layout(vec2(total - 286.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(total - 286.0);
            ui.horizontal_wrapped(|ui| {
                if principal(ui, "Subir skin") {
                    que = Some(("save", Value::Null));
                }
                if boton(ui, "Abrir carpeta") {
                    que = Some(("folder", Value::Null));
                }
            });
            texto(ui, "Tus skins guardadas", 15.0, tm().tx, true);
            if l.is_empty() {
                suave(ui, "Aún no has guardado ninguna skin. Sube un .png de 64×64 y se guardará aquí.");
            }
            for x in &l {
                let sub = format!("{}{}", t(if x["model"] == "slim" { "Fina" } else { "Clásica" }), if x["id"] == *sel { format!(" · {}", t("En uso")) } else { String::new() });
                let on = x["id"] == *a.p.mas.ver_skin;
                let r = ui.push_id(s(x, "id"), |ui| Fila { alto: 56.0, on, clic: true, lado: 36.0, lineas: &[(s(x, "name"), 13.5, true), (&sub, 12.0, false)], ..Default::default() }.ver(ui, |ui, q| {
                    a.img.pintar(ui.painter(), q, &format!("skin:{}", s(x, "file")), 6.0, Color32::WHITE);
                }, |ui| if boton_icono(ui, "trash", 28.0, tm().m, "Borrar").clicked() {
                    que = Some(("del", x.clone()));
                })).inner;
                if r.clicked() && que.is_none() {
                    que = Some(("ver", x.clone()));
                }
            }
            if ms {
                ui.add_space(6.0);
                texto(ui, "Capas", 15.0, tm().tx, true);
                if a.p.mas.cuenta.is_some() {
                    return cargando(ui, "Cargando…");
                }
                let c = lista(&a.p.mas.mojang["capes"]).to_vec();
                if c.is_empty() {
                    suave(ui, "Tu cuenta no tiene capas.");
                    return;
                }
                if let Some(k) = chips(ui, std::iter::once(("", "Sin capa".to_string(), true)).chain(c.iter().map(|x| (s(x, "id"), s(x, "alias").to_string(), true))), &a.p.mas.capa) {
                    a.p.mas.capa = k;
                    poner_capa(a);
                }
                if si(ui, a.p.mas.haciendo.is_none(), |ui| boton(ui, "Aplicar capa")) {
                    que = Some(("cape", json!(a.p.mas.capa)));
                }
            }
        });
    });
    if let Some((k, x)) = que {
        con_skin(a, k, x);
    }
}
fn poner_capa(a: &mut App) {
    let m = &mut a.p.mas;
    let f = lista(&m.mojang["capes"]).iter().find(|c| !m.capa.is_empty() && c["id"] == *m.capa).and_then(|c| c["file"].as_str()).and_then(|f| image::open(f).ok()).map(|i| i.into_rgba8());
    m.fig.poner_capa(f);
}
fn con_skin(a: &mut App, k: &str, x: Value) {
    let recarga = |a: &mut App| if a.pag == Pag::Skin { cargar_skins(a) };
    let id = x["id"].clone();
    let ok = move |s: &'static str| move |a: &mut App, r: Result<Value>| {
        a.p.mas.haciendo = None;
        match r {
            Ok(r) if r["canceled"] == true => return,
            Ok(_) => a.flash(s),
            Err(e) => a.flash(e.msg),
        }
        recarga(a);
    };
    match k {
        "ver" => {
            a.p.mas.ver_skin = s(&x, "id").into();
            vestir(&mut a.p.mas);
        }
        "model" => {
            if let Err(e) = a.ya("skin:model", x) {
                a.flash(e.msg);
            }
            recarga(a);
        }
        "use" => {
            a.p.mas.haciendo = Some(String::new());
            a.pide("skin:use", id, move |a, r| {
                let ms = r.as_ref().is_ok_and(|r| r["mode"] == "microsoft");
                ok(if ms { "Skin cambiada en tu cuenta ✓ (puede tardar un momento en verse en el juego)" } else { "Skin aplicada ✓ Solo tú la verás al jugar" })(a, r);
            });
        }
        "unset" => a.pide("skin:unset", Value::Null, ok("Vuelves a la skin de tu nombre")),
        "name" => a.abre(mv::NombreSkin::nueva(&x)),
        "png" => a.pide("skin:replace", id, ok("PNG cambiado ✓")),
        "save" => a.pide("skin:save", json!({"name": "", "model": "classic"}), move |a, r| {
            if let Some(i) = r.as_ref().ok().and_then(|r| r["id"].as_str()) {
                a.p.mas.ver_skin = i.into();
            }
            ok("Skin guardada en la carpeta del launcher ✓")(a, r);
        }),
        "folder" => a.orden("skin:folder", Value::Null),
        "cape" => {
            a.p.mas.haciendo = Some(String::new());
            let hay = x != "";
            a.pide("cape:set", x, ok(if hay { "Capa cambiada ✓" } else { "Capa quitada ✓" }));
        }
        "del" => a.pregunta("¿Eliminar esta skin? Se borra de la carpeta del launcher.", move |a| a.pide("skin:del", id, ok("Skin eliminada"))),
        _ => {}
    }
}
/// Vuelve a leer la lista sin tocar el visor ni lo que respondió Mojang.
pub fn cargar_skins(a: &mut App) {
    a.img.vaciar();
    a.p.mas.d = Some(a.espera(|c| ipc::atender(c, "skin:list", &Value::Null)));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horas_legibles() {
        assert_eq!([horas(36_000_000), horas(5_400_000), horas(1_200_000), horas(0)], ["10 h", "1,5 h", "20 min", "0 min"]);
    }
    #[test]
    fn reparte_por_semanas_meses_y_dias() {
        let en = |a: i64, m: u32, d: u32| json!({"dia": [a, m, d], "ms": 3_600_000u64});
        let l = [en(2026, 12, 21), en(2026, 12, 24), en(2026, 12, 20), en(2025, 2, 3)];
        let l: Vec<&Value> = l.iter().collect();
        let c = cubos("", &l, (2026, 12, 24));
        assert_eq!((c.len(), c[7].n.as_str(), c[7].ms, c[6].ms), (8, "21/12", 7_200_000, 3_600_000));
        let c = cubos("2026", &l, (2026, 12, 24));
        assert_eq!((c.len(), c[11].ms), (12, 10_800_000));
        let c = cubos("2025-02", &l, (2026, 12, 24));
        assert_eq!((c.len(), c[2].ms, c[27].n.as_str()), (28, 3_600_000, "28"));
        assert_eq!(cinco(&l, |_| Some("a".into())), [("a".to_string(), 14_400_000)]);
    }
}
