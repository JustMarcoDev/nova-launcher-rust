//! Ajustes → Menú de Nova: lo que se ve y hace el menú de dentro del juego. Se guarda en `nova/menu.json`, que es lo que lee el mod.
use crate::ajustes::fila_aj;
use crate::app::*;
use crate::controles::*;
use crate::idioma::t;
use crate::ventanas::{lista, s};
use egui::{vec2, Align, Color32, Layout, Ui};
use serde_json::{json, Map, Value};

#[derive(Default)]
pub struct Estado {
    v: Value,
    fallo: String,
    /// Lo que se está arrastrando: se guarda al soltar.
    texto: Option<f64>,
    perfil: String,
    nombre: Option<String>,
    regla: (String, String),
}
impl Estado {
    /// Se vuelve a leer: el juego también cambia este archivo.
    pub fn olvidar(&mut self) {
        self.v = Value::Null;
    }
}
const HUD: [&str; 10] = ["fps", "cps", "xyz", "keys", "state", "armor", "pots", "clock", "compass", "session"];
type Interruptor = (&'static str, &'static str, &'static str, &'static str, bool);
const SI: [Interruptor; 12] = [
    ("hud.zoom.on", "eye", "Zoom con tecla", "Mantén la tecla (C de fábrica) para acercar la vista; la tecla se cambia en el juego, en «Editar HUD»", true),
    ("chat.time", "term", "Chat: hora", "Pone [HH:mm] delante de cada mensaje", false),
    ("chat.copy", "term", "Chat: copiar mensajes", "Clic derecho sobre un mensaje para copiarlo", false),
    ("chat.search", "term", "Chat: buscador", "Un buscador en el chat abierto que filtra el historial", false),
    ("chat.mention", "term", "Chat: menciones", "Resalta y suena suave cuando alguien dice tu nombre", false),
    ("showCape", "skin", "Capa de Nova", "Los jugadores con Nova llevan una capa de Nova", true),
    ("toasts", "bolt", "Avisos del launcher en el juego", "Descarga terminada, actualización lista y copia de seguridad hecha aparecen 5 s en una esquina", true),
    ("showNova", "users", "Mostrar que uso Nova", "Los demás con Nova ven el logo junto a tu nombre", true),
    ("move.freelook.on", "eye", "Freelook", "Mantén una tecla (Alt de fábrica) para mirar alrededor sin girar al jugador", false),
    ("move.sprint.on", "play", "Sprint fijo", "Una pulsación activa el sprint y otra lo desactiva", false),
    ("move.crouch.on", "down", "Agacharse fijo", "Una pulsación te agacha y otra te levanta", false),
    ("acc.launcher", "eye", "Accesibilidad: usar la del launcher", "El launcher copia aquí su tamaño de texto, alto contraste y reducir animaciones al lanzar el juego", false),
];
const ACC: [Interruptor; 2] = [
    ("acc.contrast", "contrast", "Alto contraste", "Fondos opacos, bordes y texto en blanco puro", false),
    ("acc.motion", "eye", "Reducir movimiento", "Sin animaciones y con el fondo como imagen fija del primer fotograma", false),
];
fn valor<'a>(c: &'a Value, ruta: &str) -> &'a Value {
    ruta.split('.').fold(c, |v, k| &v[k])
}
fn parche(ruta: &str, v: Value) -> Value {
    ruta.rsplit('.').fold(v, |v, k| json!({k: v}))
}
fn pon(a: &mut App, p: Value) {
    if let Err(e) = a.ya("nmenu:set", p) {
        a.flash(e.msg);
    }
    leer(a);
}
fn leer(a: &mut App) {
    let r = a.ya("nmenu:get", Value::Null);
    let m = &mut a.aj.menu;
    match r {
        Ok(v) => (m.v, m.fallo) = (v, String::new()),
        Err(e) => (m.v, m.fallo) = (json!({}), e.msg),
    }
}
/// Los perfiles del HUD; «default» nunca va vacío, o el mod no sabría a qué volver.
fn perfiles(c: &Value) -> Map<String, Value> {
    let mut o = c["hudProfiles"].as_object().cloned().unwrap_or_default();
    if o.get("default").and_then(Value::as_object).is_none_or(Map::is_empty) {
        let d: Map<String, Value> = HUD.iter().filter(|k| c["hud"][**k].is_object()).map(|k| (k.to_string(), c["hud"][*k].clone())).collect();
        o.insert("default".into(), Value::Object(d));
    }
    o
}
fn nombre_perfil(k: &str) -> String {
    if k == "default" { t("Predeterminado") } else { k.into() }
}
fn libre(o: &Map<String, Value>, base: &str) -> String {
    let base = base.trim_end_matches(|c: char| c.is_ascii_digit()).trim();
    let base = if base.is_empty() || base == "default" { t("Perfil") } else { base.chars().take(20).collect() };
    if !o.contains_key(&base) {
        return base;
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| !o.contains_key(n)).unwrap_or(base)
}
fn conjuntos(a: &mut App, p: Map<String, Value>, r: Map<String, Value>) {
    pon(a, json!({"_set": {"hudProfiles": p, "hudRules": r}}));
}
fn conmutar(a: &mut App, ui: &mut Ui, c: &Value, l: &[Interruptor]) {
    for (k, ic, n, d, def) in l {
        ui.push_id(k, |ui| fila_aj(ui, ic, &t(n), &t(d), 46.0, false, false, |ui| {
            let mut v = valor(c, k).as_bool().unwrap_or(*def);
            if interruptor(ui, &mut v, n) {
                pon(a, parche(k, json!(v)));
            }
        }));
    }
}
pub fn ui(a: &mut App, ui: &mut Ui) {
    if a.aj.menu.v.is_null() {
        leer(a);
    }
    if !a.aj.menu.fallo.is_empty() {
        let f = a.aj.menu.fallo.clone();
        texto(ui, &f, 13.0, ROJO, false);
    }
    let v = a.aj.menu.v.clone();
    let c = &v["cfg"];
    suave(ui, "Es el menú que ves dentro de Minecraft. Los cambios se notan al volver a abrir el juego, y son los mismos ajustes que tiene el menú.");
    fila_aj(ui, "orbit", &t("Fondo del menú"), &t("Una imagen o un vídeo tuyo (png, jpg, webp, gif, mp4, webm, mov o mkv)"), 0.0, false, false, |ui| {
        let on = c["bg"].as_str().unwrap_or("hole").to_string();
        if let Some(k) = chips(ui, lista(&v["bgs"]).iter().map(|b| (s(b, "id"), t(s(b, "name")), true)).chain([("+", t("+ Añadir fondo…"), true)]), &on) {
            if k != "+" {
                pon(a, json!({"bg": k}));
                return a.leer_fondo();
            }
            a.pide("nmenu:addbg", Value::Null, |a, r| match r {
                Ok(r) => if let Some(f) = lista(&r["added"]).first().and_then(Value::as_str) {
                    pon(a, json!({"bg": format!("f:{f}")}));
                    a.leer_fondo();
                    a.flash(if lista(&r["added"]).len() == 1 { "Fondo añadido y elegido" } else { "Fondos añadidos; el primero ya está elegido" });
                },
                Err(e) => a.flash(e.msg),
            });
        }
    });
    fila_aj(ui, "palette", &t("Color de los botones"), "", 0.0, false, false, |ui| {
        let (l, n) = (lista(&v["accents"]), lista(&v["accentVals"]));
        let on = n.iter().position(|x| *x == c["accent"]).unwrap_or(0);
        if let Some(k) = muestras(ui, l.iter().filter_map(Value::as_str).map(|x| (x, x, color(x).unwrap_or(Color32::WHITE))), l.get(on).and_then(Value::as_str).unwrap_or("")) {
            if let Some(i) = l.iter().position(|x| *x == *k) {
                pon(a, json!({"accent": n[i]}));
            }
        }
    });
    conmutar(a, ui, c, &SI);

    ui.add_space(8.0);
    texto(ui, "Accesibilidad del menú de Nova", 15.0, tm().tx, true);
    suave(ui, "Afecta a todas las pantallas del mod y al HUD. Si «usar la del launcher» está activado, estos valores se sustituyen al lanzar.");
    fila_aj(ui, "type", &t("Escala del texto"), "", 230.0, false, false, |ui| {
        let mut x = a.aj.menu.texto.or(valor(c, "acc.text").as_f64()).unwrap_or(100.0);
        ui.allocate_ui_with_layout(vec2(56.0, 24.0), Layout::right_to_left(Align::Center), |ui| {
            ui.set_width(56.0);
            dato(ui, &format!("{x}%"), 12.5, tm().tx, true)
        });
        if deslizador(ui, &mut x, 80.0, 150.0, 10.0, 150.0, "Escala del texto").0 {
            a.aj.menu.texto = Some(x);
        }
    });
    if a.aj.menu.texto.is_some() && !ui.input(|i| i.pointer.any_down()) {
        if let Some(x) = a.aj.menu.texto.take() {
            pon(a, json!({"acc": {"text": x as i64}}));
        }
    }
    conmutar(a, ui, c, &ACC);
    fila_aj(ui, "bolt", &t("Modo FPS: objetivo"), &t("El Modo FPS sube o baja los recortes (distancias, partículas, nubes…) para acercarse a este número de FPS. No es una garantía: si el equipo no llega, el juego lo dice."), 0.0, false, false, |ui| {
        let on = valor(c, "fps.goal").as_i64().unwrap_or(60).to_string();
        if let Some(k) = chips(ui, ["30", "60", "90", "120", "144"].map(|x| (x, x.to_string(), true)), &on) {
            pon(a, json!({"fps": {"goal": k.parse::<i64>().unwrap_or(60)}}));
        }
    });
    hud(a, ui, c);
}
fn hud(a: &mut App, ui: &mut Ui, c: &Value) {
    ui.add_space(8.0);
    texto(ui, "Perfiles del HUD", 15.0, tm().tx, true);
    suave(ui, "Cada servidor puede tener su propia distribución. Al entrar en un servidor se aplica su perfil y, al salir, el predeterminado. Los perfiles son los mismos que en el juego (Editar HUD → Perfiles).");
    let (mut p, mut r) = (perfiles(c), c["hudRules"].as_object().cloned().unwrap_or_default());
    if !p.contains_key(&a.aj.menu.perfil) {
        a.aj.menu.perfil = "default".into();
        a.aj.menu.nombre = None;
    }
    let ks: Vec<String> = std::iter::once("default".to_string()).chain(p.keys().filter(|k| *k != "default").cloned()).collect();
    let el = a.aj.menu.perfil.clone();
    let mut guarda = false;
    if let Some(k) = chips(ui, ks.iter().map(|k| (k.as_str(), nombre_perfil(k), true)), &el) {
        a.aj.menu.perfil = k;
        a.aj.menu.nombre = None;
    }
    let propio = el != "default";
    ui.horizontal_wrapped(|ui| {
        let nuevo = if mini(ui, "Nuevo", Tipo::Normal) { Some((libre(&p, ""), json!({}))) } else if mini(ui, "Duplicar", Tipo::Normal) { Some((libre(&p, &el), p[&el].clone())) } else { None };
        if let Some((n, d)) = nuevo {
            p.insert(n.clone(), d);
            a.aj.menu.perfil = n;
            guarda = true;
        }
        if propio {
            if mini(ui, "Renombrar", Tipo::Normal) {
                a.aj.menu.nombre = Some(el.clone());
            }
            if mini(ui, "Borrar", Tipo::Peligro) {
                let (mut p, mut r, el) = (p.clone(), r.clone(), el.clone());
                a.pregunta(format!("¿Borrar el perfil «{el}»?"), move |a| {
                    p.remove(&el);
                    r.retain(|_, v| *v != *el);
                    conjuntos(a, p, r);
                });
            }
        }
    });
    if let Some(mut n) = a.aj.menu.nombre.take() {
        let mut sigue = true;
        ui.horizontal(|ui| {
            campo_de(ui, "hudn", &mut n, "Nombre del perfil", 220.0, 24, false);
            if mini(ui, "Guardar nombre", Tipo::Principal) {
                let x = n.trim().to_string();
                if x == el {
                    sigue = false;
                } else if x.is_empty() || x.contains(['"', '\\']) || p.contains_key(&x) {
                    a.flash("Ese nombre no vale");
                } else if let Some(d) = p.remove(&el) {
                    p.insert(x.clone(), d);
                    r.values_mut().filter(|v| **v == *el).for_each(|v| *v = json!(x));
                    a.aj.menu.perfil = x;
                    (guarda, sigue) = (true, false);
                }
            }
            if mini(ui, "Cancelar", Tipo::Normal) {
                sigue = false;
            }
        });
        if sigue {
            a.aj.menu.nombre = Some(n);
        }
    }
    etiqueta(ui, "Servidores con perfil");
    let op: Vec<(String, String)> = ks.iter().map(|k| (k.clone(), nombre_perfil(k))).collect();
    if r.is_empty() {
        suave(ui, "Ninguno todavía.");
    }
    let mut quita = None;
    for (k, v) in r.iter_mut() {
        let n = if k == "singleplayer" { t("Un jugador") } else { k.clone() };
        ui.push_id(k.as_str(), |ui| Fila { alto: 48.0, lineas: &[(&n, 13.0, true)], ..Default::default() }.ver(ui, |_, _| {}, |ui| {
            if mini(ui, "Quitar", Tipo::Peligro) {
                quita = Some(k.clone());
            }
            let mut x = v.as_str().unwrap_or("default").to_string();
            if selector(ui, "hr", &mut x, &op, 170.0) {
                *v = json!(x);
                guarda = true;
            }
        }));
    }
    if let Some(k) = quita {
        r.remove(&k);
        guarda = true;
    }
    ui.horizontal_wrapped(|ui| {
        let m = &mut a.aj.menu;
        campo_de(ui, "hrn", &mut m.regla.0, "play.ejemplo.com o singleplayer", 260.0, 120, false);
        if !ks.contains(&m.regla.1) {
            m.regla.1 = "default".into();
        }
        selector(ui, "hrp", &mut m.regla.1, &op, 170.0);
        if boton(ui, "Añadir") {
            let h = m.regla.0.trim().to_lowercase();
            if h.is_empty() {
                a.flash("Escribe la dirección del servidor");
            } else {
                r.insert(h, json!(m.regla.1));
                m.regla.0.clear();
                guarda = true;
            }
        }
    });
    if guarda {
        conjuntos(a, p, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parches_y_nombres() {
        assert_eq!(parche("move.sprint.on", json!(true)), json!({"move": {"sprint": {"on": true}}}));
        assert_eq!(valor(&json!({"chat": {"time": true}}), "chat.time"), true);
        let p = perfiles(&json!({"hud": {"fps": {"on": true}, "zoom": {"on": true}}, "hudProfiles": {"PvP": {}}}));
        assert_eq!(p["default"], json!({"fps": {"on": true}}));
        assert_eq!((libre(&p, "PvP"), libre(&p, "default")), ("PvP 2".to_string(), "Perfil".to_string()));
    }
}
