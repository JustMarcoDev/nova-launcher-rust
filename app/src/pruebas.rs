//! Abre todas las ventanas sin pantalla: ninguna puede fallar ni salirse. Con `NOVA_FOTOS` guarda además cómo quedan.
use super::*;
use crate::anfitrion::{Anfitrion, Ev};
use crate::pintor::{Caja, Pintor};
use egui::RawInput;
use std::sync::{mpsc, Arc, Mutex};
use winit::platform::windows::EventLoopBuilderExtWindows;

const W: usize = 1100;
const H: usize = 680;

/// Winit solo deja crear un bucle de ventanas por programa: lo comparten todas las pruebas.
fn proxy() -> winit::event_loop::EventLoopProxy<Ev> {
    static P: std::sync::OnceLock<winit::event_loop::EventLoopProxy<Ev>> = std::sync::OnceLock::new();
    P.get_or_init(|| winit::event_loop::EventLoop::<Ev>::with_user_event().with_any_thread(true).build().unwrap().create_proxy()).clone()
}
fn version(n: u32) -> Version {
    Version { nombre: format!("Sodium 0.{n}"), num: format!("mc1.21.1-0.{n}"), mc: vec!["1.21".into(), "1.21.1".into()], ld: vec!["fabric".into(), "neoforge".into()], tipo: if n == 3 { "beta" } else { "release" }.into(), fecha: "2025-05-04T10:00:00Z".into(), archivo: json!({"filename": format!("s{n}.jar")}), deps: vec![] }
}
fn hit() -> Hit {
    Hit { id: "AANobbMI".into(), slug: "sodium".into(), t: "Sodium".into(), d: "Rendimiento".into(), i: String::new(), a: "jellysquid3".into(), dl: 1000, fl: 10, mc: "1.21.1".into(), ld: "Fabric".into(), c: vec![] }
}

#[test]
fn todas_las_ventanas_se_dibujan() {
    let dir = std::env::temp_dir().join(format!("nova-ventanas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, rx) = mpsc::channel();
    let core = nova_core::Core::abrir(dir.clone(), &[], Arc::new(Anfitrion { tx: Mutex::new(tx.clone()), proxy: proxy() })).unwrap();
    let i = ipc::atender(&core, "inst:save", &json!({"name": "Mi Fabric", "mc": "1.21.1", "ld": "Vanilla", "type": "release", "manual": true})).unwrap();
    let id = s(&i, "id").to_string();
    let ctx = Context::default();
    let mut a = App::nueva(core.clone(), tx, rx, proxy(), &ctx);
    a.leer_instancias();
    let mut p = Pintor::default();
    let fotos = std::env::var_os("NOVA_FOTOS").map(std::path::PathBuf::from);
    let espera = |a: &App, v: Value| a.espera(move |_| Ok(v));

    let revision = json!({"problems": [{"t": "loader", "name": "Embeddium", "ld": "Fabric", "has": "Forge", "file": "embeddium.jar"}, {"t": "mc", "name": "Mod Viejo", "mc": "1.16.5", "now": "1.21.1", "file": "viejo.jar"}, {"t": "other", "name": "Sodium", "other": "OptiFine", "file": "sodium.jar"}], "missing": [{"by": ["Mod Menu"], "name": "Cloth Config", "pid": "x"}]});
    let fallo = json!({"id": id, "name": "Mi Fabric", "mc": "1.21.1", "ld": "Fabric", "code": 1, "help": "ram", "tail": (0..30).map(|n| format!("[12:00:{n:02}] [main/ERROR]: java.lang.OutOfMemoryError: Java heap space en una línea bastante larga")).collect::<Vec<_>>(), "file": "x.log", "report": "r.txt", "cause": {"id": "ram", "t": "Falta de memoria RAM", "d": "Minecraft se quedó sin memoria.", "hint": "-Xmx4G"}});
    let limpieza = json!({"running": false, "cats": [{"id": "v", "title": "Versiones sin usar", "desc": "Ninguna instancia las usa", "count": 3, "size": 734003200u64, "sample": ["1.20.1", "1.19.4"]}]});
    let otros = json!([{"src": "prism", "label": "Prism", "name": "Survival", "dir": "C:/x", "mc": "1.20.1", "ld": "Fabric", "worlds": 2, "mods": 14, "unsupported": ""}, {"src": "cf", "label": "CurseForge", "name": "Raro", "dir": "C:/y", "mc": null, "ld": "Quilt", "worlds": 0, "mods": 1, "unsupported": "Quilt no es compatible"}]);
    let mut paso2 = Instalar::nuevo(hit(), "mod".into());
    (paso2.v, paso2.paso2, paso2.ld, paso2.inst) = (Some(version(1)), true, "Fabric".into(), "?".into());
    let mut paso1 = Instalar::nuevo(hit(), "mod".into());
    paso1.l = Some(a.espera(|_| Ok((0..9).map(version).collect())));
    let mut pack = VersionPack::nueva(hit());
    pack.l = Some(a.espera(|_| Ok((0..9).map(version).collect())));
    let l: Vec<(&str, Box<dyn Modal>)> = vec![
        ("error", Box::new(ErrorDescarga { tit: "No se pudo instalar", que: "Sodium".into(), msg: "Servidor caído".into(), informe: "C:\\x\\informe.txt".into() })),
        ("cuentas", Box::new(CuentasV)),
        ("nueva-cuenta", Box::new(NuevaCuenta::nueva(false))),
        ("novedades", Box::new(Novedades)),
        ("perfiles", Box::new(Perfiles::default())),
        ("crear", Box::new(Crear::nueva(&a))),
        ("gestor", Box::new(Gestor::nuevo(&a, &id).unwrap())),
        ("opciones", Box::new(Opciones::nueva(&a, &id).unwrap())),
        ("duplicar", Box::new(Duplicar { i: i.clone(), ya: true })),
        ("exportar", Box::new(Exportar { i: i.clone(), clase: "zip".into(), mundos: true, r: None })),
        ("importar", Box::new(Importar { l: espera(&a, otros), estado: Default::default() })),
        ("revision", Box::new(Revision::nueva(id.clone(), String::new(), revision))),
        ("fallo", Box::new(Fallo(fallo))),
        ("shaders", Box::new(Shaders { i: i.clone(), luego: None, ya: None, error: "No hay una versión".into() })),
        ("instalar1", Box::new(paso1)),
        ("instalar2", Box::new(paso2)),
        ("pack", Box::new(pack)),
        ("soltados", Box::new(Soltados::nuevo(&a, json!([{"path": "C:/a.jar", "name": "sodium.jar", "size": 1000000, "kind": "mod"}, {"path": "C:/b.zip", "name": "cosas.zip", "size": 5, "kind": "unknown"}])))),
        ("limpieza", Box::new(Limpieza { r: espera(&a, limpieza), no: HashSet::new(), ya: None })),
        ("legal", Box::new(Legal(Some("Licencia\nMIT\n".repeat(200))))),
        ("restablecer", Box::new(Restablecer)),
        ("idioma", Box::new(Idioma::default())),
        ("asistente", Box::new(Asistente::nuevo(&a))),
    ];
    std::thread::sleep(std::time::Duration::from_millis(400));
    for (k, (n, m)) in l.into_iter().enumerate() {
        a.cfg["lang"] = json!(if fotos.is_none() && k % 2 == 1 { "de" } else { "es" });
        idioma::elegir(s(&a.cfg, "lang"));
        // lo que el launcher abre solo la primera vez
        a.cierra();
        a.sin_pendientes();
        a.modal = Some(m);
        let mut b = vec![0u32; W * H];
        for v in 0..4 {
            let ent = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(W as f32, H as f32))), time: Some(k as f64 * 10.0 + v as f64 * 0.5), ..Default::default() };
            let sal = ctx.run_ui(ent, |ui| a.ui(ui));
            p.texturas(&sal.textures_delta);
            b.fill(0);
            p.pintar(&mut b, W, Caja::new(0, 0, W as i32, H as i32), &ctx.tessellate(sal.shapes, 1.0), 1.0);
            p.soltar(&sal.textures_delta);
        }
        assert!(a.modal.is_some(), "«{n}» se ha cerrado sola");
        assert!(b.iter().filter(|x| **x != 0).count() > W * H / 10, "«{n}» sale vacía");
        if let Some(d) = &fotos {
            let im = image::RgbImage::from_fn(W as u32, H as u32, |x, y| { let c = b[y as usize * W + x as usize]; image::Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]) });
            im.save(d.join(format!("v-{n}.png"))).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn el_raton_y_el_teclado_mandan() {
    let dir = std::env::temp_dir().join(format!("nova-raton-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, rx) = mpsc::channel();
    let core = nova_core::Core::abrir(dir.clone(), &[], Arc::new(Anfitrion { tx: Mutex::new(tx.clone()), proxy: proxy() })).unwrap();
    let ctx = Context::default();
    let mut a = App::nueva(core, tx, rx, proxy(), &ctx);
    a.sin_pendientes();
    let mut t = 0.0;
    let mut paso = |a: &mut App, events: Vec<egui::Event>| {
        t += 0.1;
        let ent = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(W as f32, H as f32))), time: Some(t), events, ..Default::default() };
        drop(ctx.run_ui(ent, |ui| a.ui(ui)));
    };
    let boton = |x: f32, y: f32, pressed: bool| egui::Event::PointerButton { pos: pos2(x, y), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    for _ in 0..3 {
        paso(&mut a, vec![]);
    }
    for (y, p) in [(133.0, Pag::Versiones), (241.0, Pag::Instancias), (643.0, Pag::Ajustes)] {
        paso(&mut a, vec![egui::Event::PointerMoved(pos2(38.0, y))]);
        paso(&mut a, vec![boton(38.0, y, true)]);
        paso(&mut a, vec![boton(38.0, y, false)]);
        paso(&mut a, vec![]);
        assert!(a.pag == p);
    }
    // arrastrar la barra de arriba mueve la ventana
    a.ordenes.clear();
    paso(&mut a, vec![egui::Event::PointerMoved(pos2(400.0, 20.0))]);
    paso(&mut a, vec![boton(400.0, 20.0, true)]);
    paso(&mut a, vec![egui::Event::PointerMoved(pos2(440.0, 30.0))]);
    paso(&mut a, vec![]);
    assert!(a.ordenes.iter().any(|o| matches!(o, Orden::Mover)));
    paso(&mut a, vec![boton(440.0, 30.0, false)]);
    let tecla = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    paso(&mut a, vec![tecla(Key::Num1, egui::Modifiers::ALT)]);
    assert!(a.pag == Pag::Inicio);
    a.abre(CuentasV);
    paso(&mut a, vec![]);
    paso(&mut a, vec![]);
    assert!(a.modal.is_some());
    paso(&mut a, vec![tecla(Key::Escape, Default::default())]);
    paso(&mut a, vec![]);
    assert!(a.modal.is_none(), "Esc cierra la ventana");
    let _ = std::fs::remove_dir_all(dir);
}
