//! Lo que el núcleo pide a la ventana y a Windows.
use nova_core::error::{Error, Result};
use nova_core::{datos, sistema, Host, Ventana};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

/// Se cerró la ventana con Minecraft abierto: el launcher termina cuando lo haga el juego.
static SALIR: AtomicBool = AtomicBool::new(false);
pub fn salir_al_terminar(si: bool) {
    SALIR.store(si, SeqCst);
}

pub struct Anfitrion(pub AppHandle);

pub fn mostrar(app: &AppHandle) {
    salir_al_terminar(false);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn fallo(e: impl std::fmt::Display) -> Error {
    Error::new(format!("Windows no ha podido completarlo ({e})"))
}

impl Anfitrion {
    fn ventana(&self) -> Option<WebviewWindow> {
        self.0.get_webview_window("main")
    }
    fn dialogo(&self, titulo: &str, tipo: &str, ext: &[&str]) -> FileDialogBuilder<tauri::Wry> {
        let d = self.0.dialog().file().set_title(titulo).add_filter(tipo, ext);
        match self.ventana() {
            Some(w) => d.set_parent(&w),
            None => d,
        }
    }
}

impl Host for Anfitrion {
    fn emitir(&self, canal: &str, datos: Value) {
        let fin = canal == "running" && datos == 0;
        // un solo aviso con todos los canales: así llegan en orden
        let _ = self.0.emit("nova", (canal, datos));
        if canal == "crash" {
            // hay algo que explicar: la ventana vuelve aunque se hubiera cerrado
            mostrar(&self.0);
        }
        if fin && SALIR.load(SeqCst) {
            let app = self.0.clone();
            std::thread::spawn(move || {
                // margen para guardar lo jugado y para saber si el juego falló
                std::thread::sleep(std::time::Duration::from_millis(1500));
                if SALIR.load(SeqCst) {
                    app.exit(0);
                }
            });
        }
    }
    fn notificar(&self, titulo: &str, texto: &str) {
        let _ = self.0.notification().builder().title(titulo).body(texto).show();
    }
    fn abrir_carpeta(&self, p: &Path) -> Result<()> {
        self.0.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(fallo)
    }
    fn mostrar_archivo(&self, p: &Path) -> Result<()> {
        self.0.opener().reveal_item_in_dir(p).map_err(fallo)
    }
    fn abrir_enlace(&self, u: &str) -> Result<()> {
        self.0.opener().open_url(u, None::<&str>).map_err(fallo)
    }
    fn elegir_archivos(&self, titulo: &str, varios: bool, tipo: &str, ext: &[&str]) -> Vec<PathBuf> {
        let d = self.dialogo(titulo, tipo, ext);
        let l = if varios { d.blocking_pick_files().unwrap_or_default() } else { d.blocking_pick_file().into_iter().collect() };
        l.into_iter().filter_map(|f| f.into_path().ok()).collect()
    }
    fn elegir_destino(&self, titulo: &str, nombre: &str, tipo: &str, ext: &str) -> Option<PathBuf> {
        self.dialogo(titulo, tipo, &[ext]).set_file_name(nombre).blocking_save_file()?.into_path().ok()
    }
    fn copiar_texto(&self, t: &str) -> Result<()> {
        self.0.clipboard().write_text(t).map_err(fallo)
    }
    fn ventana(&self, a: Ventana) {
        let Some(w) = Anfitrion::ventana(self) else { return };
        let _ = match a {
            Ventana::Minimizar => w.minimize(),
            Ventana::Maximizar if w.is_maximized().unwrap_or(false) => w.unmaximize(),
            Ventana::Maximizar => w.maximize(),
            Ventana::Cerrar => w.close(),
            Ventana::Ocultar => w.hide(),
            // si se cerró a propósito, no vuelve a aparecer
            Ventana::Mostrar if SALIR.load(SeqCst) => Ok(()),
            Ventana::Mostrar => {
                mostrar(&self.0);
                Ok(())
            }
        };
    }
    fn zoom(&self, f: f64) {
        if let Some(w) = Anfitrion::ventana(self) {
            let _ = w.set_zoom(f);
        }
    }
    fn acceso_directo(&self) -> Result<bool> {
        let exe = std::env::current_exe()?;
        // la ruta viaja como variable de entorno: nada que escapar dentro del guion
        let guion = "$w=New-Object -ComObject WScript.Shell;$a=$w.CreateShortcut((Join-Path $w.SpecialFolders.Item('Desktop') 'Nova Launcher Rust.lnk'));$a.TargetPath=$env:NOVA_EXE;$a.WorkingDirectory=(Split-Path $env:NOVA_EXE);$a.Save()";
        Ok(sistema::orden(Path::new("powershell.exe")).args(["-NoProfile", "-NonInteractive", "-Command", guion]).env("NOVA_EXE", exe).status()?.success())
    }
    fn reiniciar(&self, args: Vec<String>) {
        let app = self.0.clone();
        std::thread::spawn(move || {
            // que la respuesta llegue antes a la interfaz
            std::thread::sleep(std::time::Duration::from_millis(400));
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).args(args).arg(format!("--tras={}", std::process::id())).spawn();
            }
            app.exit(0);
        });
    }
}

/// Tamaño y lugar de la ventana entre una vez y otra (`window.json`).
pub struct Geometria {
    pub ancho: f64,
    pub alto: f64,
    pub maximizada: bool,
    pos: Option<(f64, f64)>,
}
impl Geometria {
    pub fn leer(root: &Path) -> Self {
        let v = datos::leer_json(&root.join("window.json")).unwrap_or(Value::Null);
        let n = |k: &str, d: f64, min: f64| v[k].as_f64().filter(|x| (min..10_000.0).contains(x)).unwrap_or(d);
        Self { ancho: n("w", 1100.0, 900.0), alto: n("h", 680.0, 560.0), maximizada: v["max"] == true, pos: v["x"].as_f64().zip(v["y"].as_f64()) }
    }
    pub fn de(w: &WebviewWindow) -> Self {
        let e = w.scale_factor().unwrap_or(1.0);
        let maximizada = w.is_maximized().unwrap_or(false);
        let t = w.inner_size().unwrap_or_default().to_logical::<f64>(e);
        // minimizada, Windows da un lugar fuera de la pantalla
        let pos = w.outer_position().ok().filter(|_| !w.is_minimized().unwrap_or(false)).map(|p| p.to_logical::<f64>(e)).map(|p| (p.x, p.y));
        Self { ancho: t.width, alto: t.height, maximizada, pos }
    }
    pub fn guardar(&self, root: &Path) {
        let f = root.join("window.json");
        let antes = datos::leer_json(&f).unwrap_or(json!({}));
        let v = match self.pos {
            // maximizada conserva el tamaño normal de antes
            _ if self.maximizada => json!({"w": antes["w"], "h": antes["h"], "x": antes["x"], "y": antes["y"], "max": true}),
            Some((x, y)) => json!({"w": self.ancho, "h": self.alto, "x": x, "y": y, "max": false}),
            None => return,
        };
        let _ = datos::guardar_json(&f, &v);
    }
    /// El lugar guardado, si sigue dentro de alguna pantalla.
    pub fn lugar(&self, app: &AppHandle) -> Option<(f64, f64)> {
        let (x, y) = self.pos?;
        app.available_monitors().ok()?.iter().any(|m| {
            let (e, p, t) = (m.scale_factor(), m.position(), m.size());
            let q = PhysicalPosition::new((x + 60.0) * e, (y + 20.0) * e);
            q.x >= p.x as f64 && q.y >= p.y as f64 && q.x < p.x as f64 + t.width as f64 && q.y < p.y as f64 + t.height as f64
        }).then_some((x, y))
    }
}
