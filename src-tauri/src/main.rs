#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Ventana de Nova Launcher. Aquí solo hay lo propio de la ventana y de Windows; el resto está en `nova-core`.
mod anfitrion;

use anfitrion::{Anfitrion, Geometria};
use nova_core::{ipc, sistema, Core};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{http, DragDropEvent, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// Única orden que admite la interfaz. Va en otro hilo: muchas peticiones esperan a internet o al disco.
#[tauri::command]
async fn ipc(core: State<'_, Arc<Core>>, canal: String, dato: Value) -> Result<Value, String> {
    let c = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || ipc::atender(&c, &canal, &dato).map_err(|e| e.msg)).await.map_err(|_| "Error interno del launcher".to_string())?
}

fn carpeta_datos() -> Option<PathBuf> {
    // NOVA_RUST_DIR permite probar con una carpeta aparte
    std::env::var_os("NOVA_RUST_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(PathBuf::from(std::env::var_os("APPDATA")?).join(".nova-rust")))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(pid) = args.iter().find_map(|a| a.strip_prefix("--tras=")?.parse().ok()) {
        sistema::esperar_proceso(pid, 15_000);
    }
    let r = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| anfitrion::mostrar(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol("nova-img", |ctx, req, resp| {
            let core = ctx.app_handle().try_state::<Arc<Core>>().map(|c| c.inner().clone());
            let u = url::form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes()).find(|x| x.0 == "u").map(|x| x.1.into_owned()).unwrap_or_default();
            tauri::async_runtime::spawn_blocking(move || {
                let r = core.ok_or(503).and_then(|c| c.imagen(&u));
                let b = http::Response::builder().header("X-Content-Type-Options", "nosniff");
                let r = match r {
                    Ok((tipo, d)) => b.header("Content-Type", tipo).header("Cache-Control", "max-age=86400").body(d),
                    Err(c) => b.status(c).body(vec![]),
                };
                if let Ok(r) = r {
                    resp.respond(r);
                }
            });
        })
        .invoke_handler(tauri::generate_handler![ipc])
        .setup(move |app| {
            let h = app.handle().clone();
            let core = match carpeta_datos().ok_or_else(|| "Windows no indica la carpeta de datos".to_string()).and_then(|d| Core::abrir(d, &args, Arc::new(Anfitrion(h))).map_err(|e| e.msg)) {
                Ok(c) => c,
                Err(e) => {
                    app.dialog().message(format!("No se ha podido abrir la carpeta de datos del launcher.\n\n{e}")).title("Nova Launcher Rust").blocking_show();
                    return Err(e.into());
                }
            };
            app.manage(core.clone());
            core.arrancar_reloj();
            let g = Geometria::leer(&core.root);
            let mut w = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Nova Launcher Rust")
                .inner_size(g.ancho, g.alto)
                .min_inner_size(900.0, 560.0)
                .decorations(false)
                .background_color(tauri::window::Color(12, 12, 16, 255))
                .data_directory(core.root.join("webview"))
                .maximized(g.maximizada)
                // la interfaz es local: cualquier otra dirección se queda fuera de la ventana
                .on_navigation(|u| matches!((u.scheme(), u.host_str()), ("tauri", _) | ("http" | "https", Some("tauri.localhost"))));
            w = match g.lugar(app.handle()) {
                Some((x, y)) => w.position(x, y),
                None => w.center(),
            };
            w.build()?;
            std::thread::spawn(move || core.podar_cache());
            Ok(())
        })
        .on_window_event(|w, e| match e {
            WindowEvent::DragDrop(d) => {
                let (fase, rutas) = match d {
                    DragDropEvent::Enter { paths, .. } => ("entra", paths.as_slice()),
                    DragDropEvent::Drop { paths, .. } => ("suelta", paths.as_slice()),
                    DragDropEvent::Leave => ("sale", &[][..]),
                    _ => return,
                };
                let _ = w.emit("nova", ("arrastre", json!({"fase": fase, "rutas": rutas.iter().take(20).map(|p| p.to_string_lossy()).collect::<Vec<_>>()})));
            }
            WindowEvent::CloseRequested { api, .. } => {
                let Some(core) = w.try_state::<Arc<Core>>() else { return };
                if let Some(v) = w.get_webview_window("main") {
                    Geometria::de(&v).guardar(&core.root);
                }
                // con Minecraft abierto se queda oculto hasta que termine, para apuntar el tiempo jugado y explicar un cierre con error
                if core.alguna_abierta() {
                    api.prevent_close();
                    let _ = w.hide();
                    anfitrion::salir_al_terminar(true);
                }
            }
            _ => {}
        })
        .run(tauri::generate_context!());
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
