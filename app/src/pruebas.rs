//! Abre todas las ventanas sin pantalla: ninguna puede fallar ni salirse. Con `NOVA_FOTOS` guarda además cómo quedan.
use super::*;
use crate::mas_ventanas as mv;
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
    Hit { id: "AANobbMI".into(), web: String::new(), slug: "sodium".into(), t: "Sodium".into(), d: "Rendimiento".into(), i: String::new(), a: "jellysquid3".into(), dl: 1000, fl: 10, mc: "1.21.1".into(), ld: "Fabric".into(), c: vec![] }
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
        ("revision", Box::new(Revision::nueva(id.clone(), Value::Null, revision))),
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
        ("capturas", Box::new(mv::Capturas::nueva(&a, "all"))),
        ("copias", Box::new(mv::Copias::nueva(&a, &id))),
        ("copiar-mundo", Box::new(mv::CopiarMundo::nueva(json!({"name": "Mi mundo", "inst": id, "folder": "w", "mc": "1.20.1"})))),
        ("compartir", Box::new(mv::Compartir::nuevo(&a, &id))),
        ("anadir-pack", Box::new(mv::Anadir::default())),
        ("anadir-pack2", Box::new(mv::Anadir::con(json!({"name": "Pack de Ana", "mc": "1.21.1", "ld": "Fabric", "lv": "0.16.9", "ram": 6, "mods": 24, "resourcepacks": 2, "shaders": 1, "size": 84000000, "missing": 1, "exists": {"id": id, "name": "Pack de Ana"}})))),
        ("banco", Box::new(mv::Banco::con(&id, json!({"why": "", "busy": false, "history": [
            {"t": 1766000000000u64, "avg": 48.0, "low1": 20.0, "ramUsed": 1800, "ram": 4, "mods": 0, "mc": "1.21.1", "ld": "Fabric", "recs": []},
            {"t": 1766500000000u64, "avg": 95.0, "low1": 61.0, "ramUsed": 1500, "ram": 4, "mods": 2, "mc": "1.21.1", "ld": "Fabric", "fpsMode": true, "recs": [{"k": "ram", "v": 6, "txt": "RAM a 6 GB"}]}]})))),
        ("favoritos", Box::new(mv::Favoritos::nueva(&ipc::atender(&core, "logros:get", &Value::Null).unwrap()))),
        ("nombre-skin", Box::new(mv::NombreSkin::nueva(&json!({"id": "x", "name": "Mi skin"})))),
        ("desinstalar", Box::new(mv::Desinstalar::default())),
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

/// Todas las páginas y apartados de Ajustes, con datos de verdad del núcleo, en español y en alemán.
#[test]
fn todas_las_paginas_se_dibujan() {
    let dir = std::env::temp_dir().join(format!("nova-paginas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (tx, rx) = mpsc::channel();
    let core = nova_core::Core::abrir(dir.clone(), &[], Arc::new(Anfitrion { tx: Mutex::new(tx.clone()), proxy: proxy() })).unwrap();
    let i = ipc::atender(&core, "inst:save", &json!({"name": "Mi Fabric", "mc": "1.21.1", "ld": "Fabric", "type": "release"})).unwrap();
    let id = s(&i, "id").to_string();
    let hoy = nova_core::datos::ahora_ms();
    let ses: Vec<Value> = (0..40u64).map(|k| json!({"key": k.to_string(), "id": id, "name": "Mi Fabric", "mc": if k % 3 == 0 { "1.20.1" } else { "1.21.1" }, "ld": "Fabric", "acc": "", "server": if k % 4 == 0 { "Hypixel" } else { "" }, "start": hoy - k * 86_400_000, "ms": 1_800_000 + k % 5 * 2_000_000})).collect();
    std::fs::write(core.pdir.join("stats.json"), json!({"v": 1, "rst": 3, "sessions": ses, "before": []}).to_string()).unwrap();
    let ctx = Context::default();
    let mut a = App::nueva(core.clone(), tx, rx, proxy(), &ctx);
    a.cargar();
    a.sin_pendientes();
    a.leer_instancias();
    let mut p = Pintor::default();
    let fotos = std::env::var_os("NOVA_FOTOS").map(std::path::PathBuf::from);
    let mut tiempo = 0.0;
    let secciones = crate::ajustes::ids();
    let l: Vec<(String, Pag, &'static str)> = PAGINAS[..PAGINAS.len() - 1].iter().map(|x| (x.1.to_string(), x.0, "")).chain(secciones.iter().map(|x| (format!("Ajustes-{x}"), Pag::Ajustes, *x))).collect();
    for (k, (n, pag, sec)) in l.into_iter().enumerate() {
        a.cfg["lang"] = json!(if fotos.is_none() && k % 2 == 1 { "de" } else { "es" });
        idioma::elegir(s(&a.cfg, "lang"));
        if sec.is_empty() { a.ve(pag) } else { crate::ajustes::ir(&mut a, sec) }
        let mut b = vec![0u32; W * H];
        for v in 0..6 {
            tiempo += 0.3;
            a.cierra();
            a.sin_pendientes();
            let ent = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(W as f32, H as f32))), time: Some(tiempo), ..Default::default() };
            let sal = ctx.run_ui(ent, |ui| a.ui(ui));
            p.texturas(&sal.textures_delta);
            b.fill(0);
            p.pintar(&mut b, W, Caja::new(0, 0, W as i32, H as i32), &ctx.tessellate(sal.shapes, 1.0), 1.0);
            p.soltar(&sal.textures_delta);
            std::thread::sleep(std::time::Duration::from_millis(if v == 0 { 120 } else { 15 }));
        }
        assert!(a.pag == pag);
        if let Some(d) = &fotos {
            let im = image::RgbImage::from_fn(W as u32, H as u32, |x, y| { let c = b[y as usize * W + x as usize]; image::Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]) });
            im.save(d.join(format!("p-{n}.png"))).unwrap();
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
    for (y, p) in [(110.0, Pag::Versiones), (275.0, Pag::Instancias), (647.0, Pag::Ajustes)] {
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
