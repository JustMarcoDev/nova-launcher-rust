//! Ajustes: cada opción es una fila de una tabla; las especiales tienen su propio control.
use crate::app::*;
use crate::controles::*;
use crate::idioma::{self, t};
use crate::{fuentes, icono, mas_ventanas, nova_menu, ventanas};
use egui::{pos2, vec2, Align, Color32, Layout, Rect, Sense, Stroke, Ui, UiBuilder};
use serde_json::{json, Value};

type Ops = &'static [(&'static str, &'static str)];
enum Q {
    Si,
    Rango(f64, f64, f64, &'static str),
    /// Pastillas: a la derecha si se da un ancho, debajo si es 0.
    Chips(Ops, f32),
    Lista(Ops),
    Esp(f32),
}
struct Op {
    k: &'static str,
    t: &'static str,
    d: &'static str,
    i: &'static str,
    q: Q,
}
const fn o(k: &'static str, i: &'static str, t: &'static str, d: &'static str, q: Q) -> Op {
    Op { k, t, d, i, q }
}
pub struct Seccion {
    id: &'static str,
    n: &'static str,
    i: &'static str,
    l: &'static [Op],
}
use Q::*;
const TEMA: Ops = &[("oscuro", "Oscuro"), ("negro", "Negro"), ("carbon", "Carbón"), ("medianoche", "Medianoche"), ("oceano", "Océano"), ("bosque", "Bosque"), ("violeta", "Violeta"), ("vino", "Vino")];
pub const ACENTOS: [(&str, &str); 9] = [("#2ee06f", "Verde"), ("#4f8cff", "Azul"), ("#8b5cff", "Violeta"), ("#22d3ee", "Cian"), ("#ff5fa8", "Rosa"), ("#ff4d4d", "Rojo"), ("#ff9f2e", "Naranja"), ("#ffd93d", "Amarillo"), ("#f2f4f8", "Blanco")];
const OBS: Ops = &[("", "Automático"), ("2ee06f", "Verde"), ("4f8cff", "Azul"), ("8b5cff", "Violeta"), ("22d3ee", "Cian"), ("ff5fa8", "Rosa"), ("ff4d4d", "Rojo"), ("ff9f2e", "Naranja"), ("ffd93d", "Amarillo"), ("f2f4f8", "Blanco")];
const ESQUINAS: Ops = &[("tl", "Arriba izquierda"), ("tc", "Arriba centro"), ("tr", "Arriba derecha"), ("bl", "Abajo izquierda"), ("bc", "Abajo centro"), ("br", "Abajo derecha")];
const SECCIONES: [Seccion; 10] = [
    Seccion { id: "gen", n: "Cuenta", i: "user", l: &[
        o("@cuentas", "user", "Cuentas de Minecraft", "", Esp(170.0)),
        o("@perfiles", "users", "Perfiles", "Una persona por perfil en este PC: cada uno con sus cuentas y ajustes", Esp(170.0)),
        o("discord", "users", "Mostrar en Discord a qué juegas", "Tu perfil enseña «Jugando a Minecraft» con la versión y el tiempo", Si),
        o("@cfkey", "key", "Clave API de CurseForge", "Opcional, para buscar mods allí. Es gratis en console.curseforge.com", Esp(260.0)),
    ] },
    Seccion { id: "game", n: "Juego", i: "cup", l: &[
        o("@ram", "chip", "Memoria RAM", "", Esp(0.0)),
        o("@diag", "info", "Diagnóstico", "Comprueba conexión, memoria, Java, espacio en disco, tu cuenta y la última partida", Esp(130.0)),
        o("modCheck", "puzzle", "Revisar los mods antes de jugar", "Avisa si un mod no es para tu versión o cargador, choca con otro o necesita una dependencia que falta", Si),
        o("autoBackup", "folder", "Copia automática de los mundos", "Antes de actualizar mods", Si),
        o("backupKeep", "folder", "Copias que se conservan por instancia", "Las más antiguas se borran solas", Chips(&[("3", "3"), ("8", "8"), ("15", "15")], 130.0)),
        o("optimize", "sliders", "Optimizar el juego", "Aplica ajustes de Java para menos tirones y un arranque más fluido (recolector G1 afinado). Se desactiva si eliges un ajuste de Java propio en la instancia", Si),
        o("conOpen", "term", "Abrir la consola al jugar", "Al lanzar Minecraft se abre la pestaña Consola con la salida del juego y el launcher no se esconde. Si lo desactivas, se minimiza mientras juegas (Modo juego)", Si),
        o("@java", "cup", "Ruta de Java", "Vacío = Java automático", Esp(260.0)),
        o("@res", "monitor", "Resolución", "Ancho × Alto", Esp(200.0)),
        o("fullscreen", "monitor", "Pantalla completa", "Abrir Minecraft a pantalla completa", Si),
        o("closeOnLaunch", "rocket", "Ocultar el launcher al jugar", "Libera recursos mientras juegas", Si),
        o("notify", "bolt", "Avisos de Windows", "Descarga terminada, actualización lista o error de Minecraft", Si),
        o("@folder", "folder", "Carpeta del juego", "Mundos, mods e instancias", Esp(130.0)),
        o("@importar", "folder", "Importar desde otro launcher", "Minecraft oficial, CurseForge o Prism/MultiMC", Esp(170.0)),
        o("@logs", "folder", "Registros del juego", "Cada partida se guarda en un archivo (se conservan las 20 últimas)", Esp(130.0)),
        o("@errs", "folder", "Informes de errores de descarga", "Si falla instalar un mod o modpack, aquí se guarda un archivo con la causa", Esp(130.0)),
    ] },
    Seccion { id: "apar", n: "Apariencia", i: "palette", l: &[
        o("@acento", "palette", "Color del launcher", "Botones, iconos y detalles", Esp(0.0)),
        o("@color", "palette", "Color personalizado", "Elige cualquier color", Esp(60.0)),
        o("theme", "contrast", "Tema de fondo", "Color base de las ventanas", Chips(TEMA, 0.0)),
        o("radius", "layout", "Redondeo de esquinas", "0% = esquinas rectas", Rango(0.0, 160.0, 10.0, "%")),
        o("panelAlpha", "contrast", "Transparencia de los paneles", "Más bajo = más cristal", Rango(30.0, 100.0, 5.0, "%")),
        o("density", "layout", "Densidad", "Espacio entre elementos", Chips(&[("compacta", "Compacta"), ("normal", "Normal"), ("comoda", "Cómoda")], 270.0)),
        o("navW", "layout", "Ancho de la barra lateral", "", Rango(60.0, 110.0, 2.0, "px")),
    ] },
    Seccion { id: "nmenu", n: "Menú de Nova", i: "orbit", l: &[] },
    Seccion { id: "ui", n: "Interfaz y fondo", i: "layout", l: &[
        o("@idioma", "globe", "Idioma", "Los textos que aún no estén traducidos se ven en español.", Esp(0.0)),
        o("showNews", "layout", "Mostrar las novedades", "Noticias oficiales de Mojang", Si),
        o("newsN", "layout", "Cantidad de novedades", "Tarjetas visibles", Chips(&[("2", "2"), ("4", "4"), ("6", "6"), ("8", "8")], 160.0)),
        o("showInst", "layout", "Mostrar tus instancias", "Tarjeta de la portada", Si),
        o("showStatus", "layout", "Mostrar la tarjeta de estado", "Cuenta, memoria, Java y versión", Si),
        o("@agujero", "orbit", "Color del agujero negro", "Borde y disco de acreción", Esp(0.0)),
        o("bgSync", "orbit", "Usar el fondo del menú de Nova", "El launcher muestra el mismo fondo que elegiste en el menú del juego: tu imagen o vídeo, o el agujero negro. Los demás se ven aquí como agujero negro", Si),
        o("bhSize", "orbit", "Tamaño", "Del agujero negro", Rango(60.0, 130.0, 5.0, "%")),
        o("bhSpeed", "orbit", "Velocidad del disco", "0% = detenido", Rango(0.0, 200.0, 10.0, "%")),
        o("bhTilt", "orbit", "Inclinación del disco", "En grados", Rango(-30.0, 30.0, 1.0, "°")),
        o("stars", "orbit", "Cantidad de estrellas", "", Rango(0.0, 200.0, 10.0, "%")),
        o("bhLens", "orbit", "Distorsión de las estrellas", "Efecto de lente gravitacional", Si),
        o("bhBloom", "orbit", "Resplandor", "Brillo suave alrededor", Si),
        o("bhOther", "orbit", "Mostrar en las demás pestañas", "Más tenue, a un lado", Si),
    ] },
    Seccion { id: "acc", n: "Accesibilidad", i: "eye", l: &[
        o("@fuente", "type", "Tipografía", "Fuente de todo el launcher", Esp(220.0)),
        o("lsp", "type", "Espaciado de letras", "", Rango(-1.0, 4.0, 0.5, "px")),
        o("lh", "type", "Interlineado", "", Rango(120.0, 200.0, 5.0, "%")),
        o("bold", "type", "Texto en negrita", "Más grueso y legible", Si),
        o("contrast", "contrast", "Alto contraste", "Bordes y textos más marcados", Si),
        o("rmotion", "eye", "Reducir animaciones", "Menos movimiento", Si),
        o("cb", "eye", "Filtro para daltonismo", "Ajusta los colores de todo el launcher", Lista(&[("Ninguno", "Ninguno"), ("Protanopia (rojo)", "Protanopia (rojo)"), ("Deuteranopia (verde)", "Deuteranopia (verde)"), ("Tritanopia (azul)", "Tritanopia (azul)"), ("Escala de grises", "Escala de grises")])),
        o("dys", "type", "Modo dislexia", "Letra más separada y espaciada, fuente clara", Si),
        o("wsp", "type", "Espacio entre palabras", "", Rango(0.0, 12.0, 1.0, "px")),
        o("navLabels", "layout", "Texto en la barra lateral", "Muestra el nombre bajo cada icono", Si),
        o("bigTargets", "contrast", "Botones y casillas grandes", "Más fáciles de pulsar", Si),
        o("solid", "contrast", "Paneles sólidos", "Sin transparencias", Si),
        o("shortcuts", "eye", "Atajos de teclado", "Navega y lanza el juego sin ratón", Si),
        o("@teclas", "term", "Atajos de teclado", "", Esp(0.0)),
    ] },
    Seccion { id: "perf", n: "Rendimiento", i: "bolt", l: &[
        o("lowRam", "chip", "Modo bajo consumo", "Para PCs con poca RAM: fondo animado ligero, vídeos del menú de Nova a menos resolución y sin clips", Si),
        o("battery", "bolt", "Modo batería", "En un portátil con batería, el juego se limita a 30 FPS y activa el Modo FPS para durar más. Automático lo detecta solo", Chips(&[("auto", "Automático"), ("always", "Siempre"), ("never", "Nunca")], 270.0)),
        o("clips", "camera", "Clips de los últimos 30 s", "", Si),
        o("@banco", "chart", "Probar rendimiento", "Mide los FPS de una instancia en un mundo de prueba y te dice qué cambiar", Esp(130.0)),
        o("gameMode", "bolt", "Modo juego", "Al lanzar Minecraft, el launcher para las animaciones y se minimiza para dejar toda la potencia al juego", Si),
        o("quality", "bolt", "Calidad del fondo animado", "Más baja = menos uso de CPU", Chips(&[("alta", "Alta"), ("media", "Media"), ("baja", "Baja"), ("off", "Estático")], 280.0)),
        o("fps", "bolt", "Límite de FPS del fondo", "30 gasta menos batería", Chips(&[("30", "30"), ("60", "60")], 110.0)),
        o("gamePrio", "bolt", "Prioridad del juego", "«Por encima de lo normal» da un poco más de CPU a Minecraft y baja la del launcher mientras juegas. Nunca usa prioridad alta ni de tiempo real", Chips(&[("normal", "Normal"), ("above", "Por encima de lo normal")], 0.0)),
        o("pauseBlur", "bolt", "Bajar la animación si la ventana no tiene el foco", "Se mueve más despacio (15 FPS) en segundo plano", Si),
        o("@preset", "bolt", "Perfil de rendimiento", "Aplica de golpe calidad, FPS y efectos", Esp(0.0)),
        o("dlLimit", "dl", "Velocidad máxima de descarga", "Útil si no quieres que las descargas llenen tu conexión", Chips(&LIMITES, 0.0)),
        o("prefetchOn", "dl", "Preparar la versión en segundo plano", "Desactivado por defecto: nada se descarga hasta que pulses Jugar. Si lo activas, al elegir una versión se descargan Java, librerías y cargador para que Jugar abra el juego al instante", Si),
        o("@cache", "refresh", "Limpiar caché del launcher", "Libera imágenes y listas guardadas; tus mundos y mods no se tocan", Esp(130.0)),
        o("@disco", "folder", "Espacio usado", "Mundos, mods, instancias y Java en la carpeta del launcher", Esp(200.0)),
        o("@limpieza", "bolt", "Limpieza de espacio", "Borra versiones y librerías sin uso y registros viejos, y te dice cuánto libera", Esp(130.0)),
    ] },
    Seccion { id: "strm", n: "Streamer", i: "users", l: &[
        o("streamer", "camera", "Overlay para OBS", "Abre un pequeño servidor solo en tu PC (127.0.0.1) con una página transparente: tu cabeza, FPS, servidor (sin IP) y tiempo de juego. Añádela en OBS como «Navegador»", Si),
        o("@obs", "globe", "Dirección para OBS", "", Esp(270.0)),
        o("stHead", "skin", "Mostrar la cabeza de tu skin", "La cabeza de la skin que llevas equipada en el launcher", Si),
        o("stSrv", "server", "Mostrar el nombre del servidor", "El servidor en el que juegas ahora: si cambias de servidor, el nombre cambia solo", Si),
        o("stIp", "eye", "Mostrar la IP del servidor", "Ojo: la verán tus espectadores. Viene desactivado", Si),
        o("stTime", "chart", "Mostrar la sesión", "El tiempo que llevas jugando en esta sesión, en directo", Si),
        o("stVer", "info", "Mostrar la versión y el cargador", "Por ejemplo 1.21.1 · Fabric + Nova, Forge o NeoForge", Si),
        o("stPos", "layout", "Posición del panel", "Dónde sale en tu escena de OBS. Va dentro del enlace: vuelve a copiarlo si lo cambias", Chips(ESQUINAS, 0.0)),
        o("stScale", "sliders", "Tamaño del panel", "Va dentro del enlace: vuelve a copiarlo si lo cambias", Rango(50.0, 200.0, 10.0, "%")),
        o("stColor", "palette", "Color del overlay", "Automático usa el color de tu menú de Nova", Chips(OBS, 0.0)),
    ] },
    Seccion { id: "about", n: "Acerca de", i: "info", l: &[
        o("@acerca", "info", "Nova Launcher Rust", "", Esp(130.0)),
        o("@upd", "refresh", "Buscar actualizaciones", "", Esp(180.0)),
        o("autoInstall", "dl", "Instalar actualizaciones automáticamente", "Se reinicia solo al terminar la descarga (cuenta atrás de 10 s que puedes cancelar). Nunca mientras juegas", Si),
        o("channel", "rocket", "Canal de actualizaciones", "Beta recibe las versiones nuevas antes, pero pueden fallar", Chips(&[("estable", "Estable"), ("beta", "Beta")], 160.0)),
        o("@archivo", "layout", "Guardar mis ajustes en un archivo", "Colores, tipografía, agujero negro y accesibilidad: para copiarlos a otro PC", Esp(210.0)),
        o("@legal", "info", "Aviso legal", "Quién hace Nova Launcher y sus licencias de terceros", Esp(130.0)),
        o("@acceso", "rocket", "Acceso directo del escritorio", "Crea el icono de Nova Launcher en tu escritorio", Esp(190.0)),
        o("@reset", "refresh", "Restablecer la personalización", "Apariencia, fondo, interfaz y accesibilidad", Esp(130.0)),
    ] },
    Seccion { id: "unin", n: "Desinstalación", i: "trash", l: &[
        o("@fabrica", "refresh", "Restablecer el launcher", "Borra instancias, perfiles y ajustes, y se reinicia. Las cuentas de Microsoft se conservan", Esp(140.0)),
        o("@quitar", "trash", "Desinstalar Nova Launcher", "Quita el programa de este PC. Puedes borrar todo, conservar solo tus cuentas premium o dejar tus datos como están", Esp(140.0)),
    ] },
];

pub struct Estado {
    sec: &'static str,
    marca: Option<(&'static str, f64)>,
    pendiente: Option<(&'static str, Value)>,
    disco: Option<Espera<u64>>,
    java: Option<String>,
    limpio: bool,
    acceso: Option<bool>,
    clave: Option<String>,
    pub menu: nova_menu::Estado,
}
impl Default for Estado {
    fn default() -> Self {
        Self { sec: "gen", marca: None, pendiente: None, disco: None, java: None, limpio: false, acceso: None, clave: None, menu: Default::default() }
    }
}
/// Para el buscador: sección, su nombre, título y descripción de cada opción.
pub fn todas() -> impl Iterator<Item = (&'static str, &'static str, &'static str, &'static str)> {
    SECCIONES.iter().flat_map(|s| s.l.iter().map(|o| (s.id, s.n, o.t, o.d)))
}
pub fn saltar(a: &mut App, sec: &'static str, tit: &'static str) {
    a.aj.sec = sec;
    a.aj.marca = Some((tit, f64::NAN));
    a.ve(Pag::Ajustes);
}

#[cfg(test)]
pub fn ids() -> [&'static str; SECCIONES.len()] {
    SECCIONES.map(|s| s.id)
}
/// Abre los Ajustes en una sección.
pub fn ir(a: &mut App, sec: &'static str) {
    a.aj.sec = sec;
    a.aj.menu.olvidar();
    a.ve(Pag::Ajustes);
}

#[allow(clippy::too_many_arguments)]
pub fn fila_aj(ui: &mut Ui, ic: &str, tit: &str, des: &str, ancho: f32, ltr: bool, marcada: bool, f: impl FnOnce(&mut Ui)) -> egui::Response {
    let g = tm();
    egui::Frame::new().fill(panel(0.0)).stroke(Stroke::new(1.0, if marcada { g.ac } else { g.l })).corner_radius(redondeo(18.0)).inner_margin(egui::Margin::symmetric(16, (13.0 * g.d) as i8)).show(ui, |ui| {
        let w = ui.available_width();
        let hueco = (w - 56.0 - if ancho > 0.0 { ancho + 14.0 } else { 0.0 }).max(80.0);
        let ga = |s: &str, tam: f32, c: Color32, n: bool| { let mut j = rico(s, tam, c, n); j.wrap.max_width = hueco; ui.painter().layout_job(j) };
        let (a, b) = (ga(tit, 13.5, g.tx, true), ga(des, 12.0, g.m, false));
        let hb = if des.is_empty() { 0.0 } else { b.size().y };
        let h = (a.size().y + hb).max(44.0);
        let (q, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        cuadro_en(ui, Rect::from_min_size(pos2(q.left(), q.center().y - 22.0), vec2(44.0, 44.0)), ic, g.ac);
        let y = q.center().y - (a.size().y + hb) / 2.0;
        let ha = a.size().y;
        ui.painter().galley(pos2(q.left() + 56.0, y), a, g.tx);
        ui.painter().galley(pos2(q.left() + 56.0, y + ha), b, g.m);
        if ancho > 0.0 {
            let r = Rect::from_min_max(pos2(q.right() - ancho, q.top()), q.max);
            let l = if ltr { Layout::left_to_right(Align::Center) } else { Layout::right_to_left(Align::Center) };
            ui.scope_builder(UiBuilder::new().max_rect(r).layout(l), f);
        } else {
            f(ui);
        }
    }).response
}

pub fn ui(a: &mut App, ui: &mut Ui) {
    titulo(ui, "Ajustes", "Elige un apartado a la izquierda. Los cambios se guardan solos.");
    let w = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        ui.allocate_ui_with_layout(vec2(200.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(200.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            for s in &SECCIONES {
                let on = s.id == a.aj.sec;
                let (q, r) = ui.allocate_exact_size(vec2(200.0, 42.0), Sense::click());
                let n = t(s.n);
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, on, &n));
                let g = tm();
                if on || r.hovered() || r.has_focus() {
                    ui.painter().rect_filled(q, redondeo(12.0), if on { g.ac.gamma_multiply(0.15) } else { Color32::from_white_alpha(12) });
                }
                let c = if on { g.ac } else { g.m };
                icono::pintar(ui.painter(), pos2(q.left() + 22.0, q.center().y), 17.0, s.i, c);
                ui.painter().text(pos2(q.left() + 42.0, q.center().y), egui::Align2::LEFT_CENTER, n, egui::FontId::new(13.0, if on { negrita() } else { egui::FontFamily::Proportional }), if on { g.tx } else { g.m });
                if r.clicked() {
                    a.aj.sec = s.id;
                    a.aj.menu.olvidar();
                }
            }
        });
        ui.allocate_ui_with_layout(vec2(w - 218.0, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w - 218.0);
            ui.spacing_mut().item_spacing.y = 10.0 * tm().d;
            if let Some(s) = SECCIONES.iter().find(|s| s.id == a.aj.sec) {
                if s.id == "nmenu" {
                    return nova_menu::ui(a, ui);
                }
                for o in s.l {
                    ui.push_id((s.id, o.k), |ui| fila(a, ui, o));
                }
            }
        });
    });
    // lo que se arrastra se guarda una vez, al soltar
    if a.aj.pendiente.is_some() && !ui.input(|i| i.pointer.any_down()) {
        if let Some((k, v)) = a.aj.pendiente.take() {
            a.guarda(json!({k: v}));
        }
    }
}
fn mientras(a: &mut App, k: &'static str, v: Value) {
    a.cfg[k] = v.clone();
    a.aj.pendiente = Some((k, v));
    a.aplicar();
}

fn fila(a: &mut App, ui: &mut Ui, o: &'static Op) {
    let ahora = ui.input(|i| i.time);
    let mut ir = false;
    let marcada = match &mut a.aj.marca {
        Some((n, f)) if *n == o.t => {
            if f.is_nan() {
                *f = ahora + 2.0;
                ir = true;
            }
            let v = *f > ahora;
            if v {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(*f - ahora));
            }
            v
        }
        _ => false,
    };
    let d = descripcion(a, o);
    let (tit, d) = (t(o.t), t(&d));
    let r = match o.q {
        Q::Si => fila_aj(ui, o.i, &tit, &d, 46.0, false, marcada, |ui| {
            let mut v = a.cfg[o.k] == true;
            if interruptor(ui, &mut v, o.t) {
                a.guarda(json!({o.k: v}));
                match o.k {
                    "lowRam" if v => a.guarda(json!({"quality": "baja", "fps": 30, "stars": 40, "bhBloom": false, "bhLens": false, "bhOther": false, "pauseBlur": true})),
                    "bgSync" => a.leer_fondo(),
                    _ => {}
                }
            }
        }),
        Rango(min, max, st, u) => fila_aj(ui, o.i, &tit, &d, 230.0, false, marcada, |ui| {
            let mut v = a.cfg[o.k].as_f64().unwrap_or(min);
            ui.allocate_ui_with_layout(vec2(56.0, 24.0), Layout::right_to_left(Align::Center), |ui| {
                ui.set_width(56.0);
                dato(ui, &format!("{v}{u}"), 12.5, tm().tx, true)
            });
            if deslizador(ui, &mut v, min, max, st, 150.0, o.t).0 {
                mientras(a, o.k, if v.fract() == 0.0 { json!(v as i64) } else { json!(v) });
            }
        }),
        Chips(l, w) => fila_aj(ui, o.i, &tit, &d, w, true, marcada, |ui| {
            let v = &a.cfg[o.k];
            let on = v.as_str().map_or_else(|| v.as_f64().map(|x| x.to_string()).unwrap_or_default(), String::from);
            if let Some(k) = chips(ui, l.iter().map(|x| (x.0, x.1.to_string(), true)), &on) {
                let v = k.parse::<i64>().map_or_else(|_| json!(k), |n| json!(n));
                a.guarda(json!({o.k: v}));
                if o.k == "channel" {
                    a.orden("upd:check", Value::Null);
                }
            }
        }),
        Lista(l) => fila_aj(ui, o.i, &tit, &d, 220.0, false, marcada, |ui| {
            let mut v = a.cfg[o.k].as_str().unwrap_or("").to_string();
            if selector(ui, o.k, &mut v, &l.iter().map(|x| (x.0.into(), x.1.into())).collect::<Vec<_>>(), 210.0) {
                a.guarda(json!({o.k: v}));
            }
        }),
        Esp(w) => fila_aj(ui, o.i, &tit, &d, w, false, marcada, |ui| especial(a, ui, o.k)),
    };
    if ir {
        r.scroll_to_me(Some(Align::Center));
    }
}
fn descripcion(a: &App, o: &Op) -> String {
    match o.k {
        "@cuentas" => {
            let (n, c) = (a.cfg["accounts"].as_array().map_or(0, Vec::len), a.cuenta());
            format!("{n} {} · {} {} ({})", t(if n == 1 { "cuenta" } else { "cuentas" }), t("en uso:"), c["name"].as_str().unwrap_or(""), if c["type"] == "microsoft" { "Microsoft" } else { "offline" })
        }
        "@ram" => format!("Tu PC tiene {} GB · recomendado: {} GB (50%)", a.total, a.recomendada()),
        "@acerca" => format!("{} {} · {} {}", t("Versión"), env!("CARGO_PKG_VERSION"), a.inst.len(), t("instancias")),
        "discord" => {
            let e = a.ya("discord:get", Value::Null).unwrap_or_default();
            let x = match e["s"].as_str() { Some("on") => format!("{} {}", t("Conectado como"), e["user"].as_str().unwrap_or("")), Some("connecting") => t("Buscando Discord en este PC…"), Some("error") => t(e["msg"].as_str().unwrap_or("")), _ => return o.d.into() };
            format!("{}. {x}", t(o.d))
        }
        "clips" => {
            let d = t("Graba la ventana del juego en un vídeo sin sonido y guarda los últimos 30 s al pulsar F8 en el juego. Se guardan en Capturas");
            let w = a.ya("clips:why", Value::Null).ok().and_then(|v| v.as_str().map(t)).unwrap_or_default();
            if w.is_empty() { d } else { format!("{d}. {w}") }
        }
        "@obs" => {
            let e = a.ya("streamer:get", Value::Null).unwrap_or_default();
            match e["err"].as_str().unwrap_or("") { "" if e["on"] == true => e["url"].as_str().unwrap_or("").into(), "" => "Activa el overlay para ver la dirección".into(), x => x.into() }
        }
        "@upd" => {
            let v = a.upd["v"].as_str().unwrap_or("");
            match a.upd["s"].as_str().unwrap_or("") {
                "checking" => "Buscando…".into(),
                "downloading" => format!("Descargando la versión {v}… {:.0}%", a.upd["p"].as_f64().unwrap_or(0.0)),
                "ready" => format!("La versión {v} ya está descargada. Reinicia para instalarla; tus mundos, mods y ajustes se conservan."),
                "none" => "Tienes la última versión".into(),
                "error" => a.upd["msg"].as_str().unwrap_or("").into(),
                _ => "Comprueba si hay una versión nueva en GitHub".into(),
            }
        }
        _ => o.d.into(),
    }
}
pub fn valor_ram(a: &mut App, ui: &mut Ui) {
    let mut v = a.cfg["ram"].as_f64().unwrap_or(4.0);
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 80.0).min(460.0);
        if deslizador(ui, &mut v, 1.0, a.total as f64, 1.0, w, "Memoria RAM").0 {
            mientras(a, "ram", json!(v as u64));
        }
        dato(ui, &format!("{v} GB"), 14.0, tm().ac, true);
    });
    if v > a.total as f64 * 0.75 {
        aviso(ui, AMARILLO, "Es más del 75% de tu RAM: el PC y el juego pueden ir peor.");
    } else if v < 2.0 {
        aviso(ui, AMARILLO, "Con menos de 2 GB Minecraft puede ir muy justo.");
    }
    let r = a.recomendada();
    if v as u64 != r && mini(ui, &format!("{} ({r} GB)", t("Usar recomendado")), Tipo::Normal) {
        a.guarda(json!({"ram": r}));
    }
    // en el asistente no pasa por la página de Ajustes
    if a.aj.pendiente.is_some() && !ui.input(|i| i.pointer.any_down()) {
        if let Some((k, v)) = a.aj.pendiente.take() {
            a.guarda(json!({k: v}));
        }
    }
}
pub fn elegir_acento(a: &mut App, ui: &mut Ui) {
    let on = a.cfg["accent"].as_str().unwrap_or("").to_string();
    if let Some(k) = muestras(ui, ACENTOS.iter().map(|x| (x.0, x.1, color(x.0).unwrap_or(Color32::WHITE))), &on) {
        a.guarda(json!({"accent": k}));
    }
}
pub fn elegir_tema(a: &mut App, ui: &mut Ui) {
    let on = a.cfg["theme"].as_str().unwrap_or("").to_string();
    if let Some(k) = chips(ui, TEMA.iter().map(|x| (x.0, x.1.to_string(), true)), &on) {
        a.guarda(json!({"theme": k}));
    }
}

#[allow(clippy::collapsible_match)]
fn especial(a: &mut App, ui: &mut Ui, k: &str) {
    match k {
        "@cuentas" => if boton(ui, "Gestionar cuentas") { a.abre(ventanas::CuentasV) },
        "@perfiles" => if boton(ui, "Gestionar perfiles") { a.gestionar_perfiles() },
        "@ram" => valor_ram(a, ui),
        "@diag" => if boton(ui, "Ejecutar") { let m = ventanas::Diagnostico::nuevo(a, ""); a.abre(m) },
        "@java" => {
            let mut v = a.aj.java.take().unwrap_or_else(|| a.cfg["javaPath"].as_str().unwrap_or("").into());
            let r = campo_de(ui, "java", &mut v, "Automático", 250.0, 400, false);
            if r.lost_focus() {
                a.guarda(json!({"javaPath": v.trim().trim_matches('"')}));
            } else if r.has_focus() {
                a.aj.java = Some(v);
            }
        }
        "@res" => {
            let ant = (a.cfg["width"].as_u64().unwrap_or(1280), a.cfg["height"].as_u64().unwrap_or(720));
            let (mut w, mut h) = ant;
            ui.spacing_mut().interact_size = vec2(80.0, 32.0);
            let rh = ui.add(egui::DragValue::new(&mut h).range(240..=8640));
            suave(ui, "×");
            let rw = ui.add(egui::DragValue::new(&mut w).range(320..=15360));
            if (w, h) != ant {
                a.cfg["width"] = json!(w);
                a.cfg["height"] = json!(h);
            }
            if [&rh, &rw].iter().any(|r| r.lost_focus() || r.drag_stopped()) {
                a.guarda(json!({"width": w, "height": h}));
            }
        }
        "@cfkey" => {
            let mut v = a.aj.clave.take().unwrap_or_else(|| a.cfg["cfKey"].as_str().unwrap_or("").into());
            let r = campo_de(ui, "cfkey", &mut v, "Sin clave", 250.0, 200, true);
            if r.lost_focus() {
                a.guarda(json!({"cfKey": v.trim()}));
            } else if r.has_focus() {
                a.aj.clave = Some(v);
            }
        }
        "@banco" => if boton(ui, "Probar") { let m = mas_ventanas::Banco::nuevo(a); a.abre(m) },
        "@obs" => {
            let e = a.ya("streamer:get", Value::Null).unwrap_or_default();
            let u = e["url"].as_str().unwrap_or("").to_string();
            let hay = e["on"] == true;
            if si(ui, hay, |ui| boton(ui, "Copiar")) {
                crate::paginas::copiar_texto(a, u.clone(), "Dirección copiada ✓");
            }
            if si(ui, hay, |ui| boton(ui, "Abrir en el navegador")) {
                a.orden("open", json!(u));
            }
        }
        "@upd" => match a.upd["s"].as_str().unwrap_or("") {
            "ready" => if principal(ui, "Reiniciar e instalar") { a.instalar_version() },
            e => {
                let ocupado = ["checking", "downloading"].contains(&e);
                if si(ui, !ocupado, |ui| boton(ui, if ocupado { "Buscando…" } else { "Buscar" })) {
                    a.orden("upd:check", Value::Null);
                }
            }
        },
        "@quitar" => if mini(ui, "Desinstalar…", Tipo::Peligro) { a.abre(mas_ventanas::Desinstalar::default()) },
        "@folder" => if boton(ui, "Abrir") { a.orden("folder", Value::Null) },
        "@logs" => if boton(ui, "Abrir") { a.orden("logs:folder", Value::Null) },
        "@errs" => if boton(ui, "Abrir") { a.orden("err:folder", Value::Null) },
        "@importar" => if boton(ui, "Buscar instancias") { let m = ventanas::Importar::nuevo(a); a.abre(m) },
        "@acento" => elegir_acento(a, ui),
        "@color" => {
            let mut c = tm().ac;
            if ui.color_edit_button_srgba(&mut c).changed() {
                mientras(a, "accent", json!(format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())));
            }
        }
        "@idioma" => {
            let on = a.cfg["lang"].as_str().unwrap_or("auto").to_string();
            let l = std::iter::once(("auto", "Automático (el del sistema)".to_string(), true)).chain(idioma::IDIOMAS.iter().map(|x| (x.0, x.1.to_string(), true)));
            if let Some(k) = chips(ui, l, &on) {
                a.guarda(json!({"lang": k}));
            }
        }
        "@agujero" => {
            let on = a.cfg["bh"].as_str().unwrap_or("").to_string();
            if let Some(k) = muestras(ui, AGUJEROS.iter().map(|x| (x.0, x.1, color(x.2).unwrap_or(Color32::WHITE))), &on) {
                a.guarda(json!({"bh": k}));
            }
        }
        "@fuente" => {
            let mut v = a.cfg["font"].as_str().unwrap_or("Segoe UI").to_string();
            let l: Vec<_> = fuentes::disponibles().into_iter().map(|n| (n.to_string(), n.to_string())).collect();
            if selector(ui, "fuente", &mut v, &l, 210.0) {
                a.guarda(json!({"font": v}));
            }
        }
        "@teclas" => for (k, d) in [("Alt + 1…8", "Inicio, Versiones, Mods, Servidores, Instancias, Consola, Redes y Ajustes"), ("Ctrl + K", "Buscar versiones, mods, instancias y ajustes"), ("Ctrl + Enter", "Lanzar el juego"), ("Esc", "Cerrar menús y avisos"), ("Tab", "Moverse entre botones")] {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(vec2(110.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(110.0);
                    dato(ui, k, 12.0, tm().ac, true)
                });
                normal(ui, d);
            });
        },
        "@preset" => {
            let l = [("Máxima calidad", json!({"quality": "alta", "fps": 60, "stars": 100, "bhBloom": true, "bhLens": true, "bhOther": true, "pauseBlur": true})), ("Equilibrado", json!({"quality": "media", "fps": 60, "stars": 70, "bhBloom": false, "bhLens": true, "bhOther": true, "pauseBlur": true})), ("Ahorro", json!({"quality": "baja", "fps": 30, "stars": 40, "bhBloom": false, "bhLens": false, "bhOther": false, "pauseBlur": true}))];
            let on = l.iter().find(|x| x.1.as_object().into_iter().flatten().all(|(k, v)| a.cfg[k] == *v)).map_or("", |x| x.0);
            if let Some(k) = chips(ui, l.iter().map(|x| (x.0, x.0.to_string(), true)), on) {
                if let Some(x) = l.into_iter().find(|x| x.0 == k) {
                    a.guarda(x.1);
                }
            }
        }
        "@cache" => if si(ui, !a.aj.limpio, |ui| boton(ui, if a.aj.limpio { "Limpio ✓" } else { "Limpiar" })) {
            a.pide("cache:clear", Value::Null, |a, r| match r { Ok(_) => a.aj.limpio = true, Err(e) => a.flash(e.msg) });
        },
        "@disco" => {
            let (hay, v) = (a.aj.disco.is_some(), a.aj.disco.as_mut().and_then(|e| e.ver().copied()));
            if si(ui, !hay || v.is_some(), |ui| boton(ui, if hay { "Recalcular" } else { "Calcular" })) {
                a.aj.disco = Some(a.espera(|c| nova_core::datos::tamano(&c.root)));
            }
            if hay {
                match v { Some(b) => dato(ui, &tamano(b), 12.5, tm().tx, true), None => suave(ui, "Calculando…") };
            }
        }
        "@limpieza" => if boton(ui, "Analizar") { let m = ventanas::Limpieza::nueva(a); a.abre(m) },
        "@acerca" => if boton(ui, "Novedades") { a.abre(ventanas::Novedades) },
        "@archivo" => {
            if boton(ui, "Importar") {
                a.pide("settings:import", Value::Null, |a, r| match r {
                    Ok(r) if r["canceled"] != true => {
                        let o = admitidos(&r["settings"]);
                        let n = o.as_object().map_or(0, |o| o.len());
                        if n == 0 {
                            return a.flash("El archivo no trae ajustes que se puedan cargar");
                        }
                        a.guarda(o);
                        a.flash(format!("{n} {}", t("ajustes cargados ✓")));
                    }
                    Err(e) => a.flash(e.msg),
                    _ => {}
                });
            }
            if boton(ui, "Exportar") {
                a.pide("settings:export", admitidos(&a.cfg), |a, r| match r {
                    Ok(r) if r["canceled"] != true => a.flash("Ajustes guardados ✓"),
                    Err(e) => a.flash(e.msg),
                    _ => {}
                });
            }
        }
        "@legal" => if boton(ui, "Leer") { a.abre(ventanas::Legal::default()) },
        "@acceso" => {
            let s = match a.aj.acceso { None => "Crear acceso directo", Some(true) => "Creado ✓", Some(false) => "No se pudo crear" };
            if boton(ui, s) {
                a.pide("shortcut:create", Value::Null, |a, r| a.aj.acceso = Some(r.is_ok_and(|v| v == true)));
            }
        }
        "@reset" => if boton(ui, "Restablecer") {
            a.pregunta("¿Restablecer toda la personalización a los valores de fábrica?", |a| {
                a.guarda(json!({"accent": "#2ee06f", "theme": "oscuro", "radius": 100, "panelAlpha": 60, "density": "normal", "navW": 76, "bh": "dorado", "bhSize": 100, "bhSpeed": 100, "bhTilt": -6, "stars": 100, "bhLens": true, "bhBloom": true, "bhOther": true,
                    "showNews": true, "newsN": 4, "showInst": true, "showStatus": true, "font": "Segoe UI", "lsp": 0, "lh": 145, "bold": false, "contrast": false, "rmotion": false, "cb": "Ninguno", "dys": false, "navLabels": false, "bigTargets": false, "solid": false, "wsp": 0, "shortcuts": true}));
            });
        },
        "@fabrica" => if mini(ui, "Restablecer…", Tipo::Peligro) { a.abre(ventanas::Restablecer) },
        _ => {}
    }
}

/// Solo los ajustes de aspecto y con valores que existen: el archivo puede venir de cualquier sitio.
fn admitidos(v: &Value) -> Value {
    let mut r = json!({});
    let hex = |v: &Value| v.as_str().is_some_and(|s| color(s).is_some());
    for o in SECCIONES.iter().filter(|s| ["apar", "ui", "acc"].contains(&s.id)).flat_map(|s| s.l) {
        let k = match o.k { "@color" => "accent", "@idioma" => "lang", "@agujero" => "bh", "@fuente" => "font", k => k };
        let x = &v[k];
        let en = |l: Ops| x.as_str().map_or_else(|| x.as_i64().map(|n| n.to_string()).unwrap_or_default(), String::from).pipe(|s| l.iter().any(|y| y.0 == s));
        let ok = match (&o.q, k) {
            (Q::Si, _) => x.is_boolean(),
            (Rango(a, b, ..), _) => x.as_f64().is_some_and(|n| (*a..=*b).contains(&n)),
            (Chips(l, _) | Lista(l), _) => en(l),
            (_, "accent") => hex(x),
            (_, "lang") => x == "auto" || idioma::IDIOMAS.iter().any(|i| x == i.0),
            (_, "bh") => AGUJEROS.iter().any(|i| x == i.0),
            (_, "font") => x.as_str().is_some_and(|f| f.len() <= 60 && f.chars().all(|c| c.is_alphanumeric() || " -.".contains(c))),
            _ => false,
        };
        if ok {
            r[k] = x.clone();
        }
    }
    r
}
trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl Pipe for String {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn un_archivo_ajeno_no_cuela_nada() {
        let v = admitidos(&json!({"accent": "#zzzzzz", "theme": "vino", "radius": 9999, "bold": "si", "javaPath": "C:/malo.exe", "newsN": 6, "bh": "azul", "lang": "xx", "font": "Arial", "ram": 99}));
        assert_eq!(v, json!({"theme": "vino", "newsN": 6, "bh": "azul", "font": "Arial"}));
    }
}
