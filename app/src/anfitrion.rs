//! Lo que el núcleo pide a la ventana y a Windows.
use crate::app::{App, Hecho};
use nova_core::error::{Error, Result};
use nova_core::{sistema, Host, Ventana};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use windows_sys::core::PCWSTR;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem as fs;
use windows_sys::Win32::System::{Memory as mem, Registry as rg, Threading as th};
use windows_sys::Win32::UI::{Shell as sh, WindowsAndMessaging as wm};
use winit::event_loop::EventLoopProxy;

/// Avisos que despiertan a la ventana.
#[derive(Debug)]
pub enum Ev {
    Despertar,
    Ventana(Ventana),
    /// Otra copia del programa, o el núcleo, quiere que se vea la ventana.
    Mostrar,
    Salir,
    Accesible(accesskit_winit::Event),
}
impl From<accesskit_winit::Event> for Ev {
    fn from(e: accesskit_winit::Event) -> Self {
        Ev::Accesible(e)
    }
}

/// Se cerró la ventana con Minecraft abierto: el launcher termina cuando lo haga el juego.
pub static SALIR: AtomicBool = AtomicBool::new(false);
/// Aquí deja una segunda copia del programa el enlace con el que la han abierto.
pub const ENLACE: &str = "enlace.txt";
pub static HWND: AtomicIsize = AtomicIsize::new(0);

pub fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Anfitrion {
    pub tx: Mutex<Sender<Hecho>>,
    pub proxy: EventLoopProxy<Ev>,
}
impl Anfitrion {
    fn ev(&self, e: Ev) {
        let _ = self.proxy.send_event(e);
    }
}
fn ejecutar(ruta: &str) -> Result<()> {
    let (op, r) = (ancho("open"), ancho(ruta));
    // SAFETY: cadenas acabadas en cero que viven durante la llamada.
    let n = unsafe { sh::ShellExecuteW(null_mut(), op.as_ptr(), r.as_ptr(), null_mut::<u16>() as PCWSTR, null_mut::<u16>() as PCWSTR, wm::SW_SHOWNORMAL) } as isize;
    if n > 32 { Ok(()) } else { Err(Error::new(format!("Windows no ha podido completarlo ({n})"))) }
}

impl Host for Anfitrion {
    fn emitir(&self, canal: &str, datos: Value) {
        let (fin, fallo) = (canal == "running" && datos == 0, canal == "crash");
        let c = canal.to_string();
        let _ = self.tx.lock().unwrap_or_else(|e| e.into_inner()).send(Box::new(move |a: &mut App| a.aviso(&c, datos)));
        self.ev(Ev::Despertar);
        if fallo {
            // hay algo que explicar: la ventana vuelve aunque se hubiera cerrado
            self.ev(Ev::Mostrar);
        }
        if fin && SALIR.load(SeqCst) {
            let p = self.proxy.clone();
            std::thread::spawn(move || {
                // margen para guardar lo jugado y para saber si el juego falló
                std::thread::sleep(std::time::Duration::from_millis(1500));
                if SALIR.load(SeqCst) {
                    let _ = p.send_event(Ev::Salir);
                }
            });
        }
    }
    fn notificar(&self, titulo: &str, texto: &str) {
        let (a, b) = (titulo.to_string(), texto.to_string());
        std::thread::spawn(move || globo(&crate::idioma::t_hilo(&a), &crate::idioma::t_hilo(&b)));
    }
    fn abrir_carpeta(&self, p: &Path) -> Result<()> {
        ejecutar(&p.to_string_lossy())
    }
    fn mostrar_archivo(&self, p: &Path) -> Result<()> {
        use std::os::windows::process::CommandExt;
        // el Explorador no admite la ruta entrecomillada como un argumento normal
        std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.to_string_lossy().replace('"', ""))).spawn()?;
        Ok(())
    }
    fn abrir_enlace(&self, u: &str) -> Result<()> {
        if !(u.starts_with("https://") || u.starts_with("http://")) {
            return Err(Error::new("Enlace no válido"));
        }
        ejecutar(u)
    }
    fn elegir_archivos(&self, titulo: &str, varios: bool, tipo: &str, ext: &[&str]) -> Vec<PathBuf> {
        let d = rfd::FileDialog::new().set_title(titulo).add_filter(tipo, ext);
        if varios { d.pick_files().unwrap_or_default() } else { d.pick_file().into_iter().collect() }
    }
    fn elegir_destino(&self, titulo: &str, nombre: &str, tipo: &str, ext: &str) -> Option<PathBuf> {
        rfd::FileDialog::new().set_title(titulo).add_filter(tipo, &[ext]).set_file_name(nombre).save_file()
    }
    fn copiar_texto(&self, t: &str) -> Result<()> {
        arboard::Clipboard::new().and_then(|mut c| c.set_text(t)).map_err(|e| Error::new(format!("Windows no ha podido completarlo ({e})")))
    }
    fn ventana(&self, a: Ventana) {
        // si se cerró a propósito, no vuelve a aparecer
        if a != Ventana::Mostrar || !SALIR.load(SeqCst) {
            self.ev(Ev::Ventana(a));
        }
    }
    fn abrir_archivo(&self, p: &Path) -> Result<()> {
        ejecutar(&p.to_string_lossy())
    }
    fn copiar_imagen(&self, p: &Path) -> Result<()> {
        let i = image::open(p).map_err(|_| Error::new("No se pudo leer la imagen"))?.into_rgba8();
        let d = arboard::ImageData { width: i.width() as usize, height: i.height() as usize, bytes: i.into_raw().into() };
        arboard::Clipboard::new().and_then(|mut c| c.set_image(d)).map_err(|e| Error::new(format!("Windows no ha podido completarlo ({e})")))
    }
    fn a_papelera(&self, p: &Path) -> Result<()> {
        // la lista de rutas acaba en dos ceros
        let mut n = ancho(&p.to_string_lossy().replace('/', "\\"));
        n.push(0);
        // SAFETY: estructura puesta a cero, con una cadena que vive durante la llamada.
        let (r, no) = unsafe {
            let mut o: sh::SHFILEOPSTRUCTW = std::mem::zeroed();
            o.wFunc = sh::FO_DELETE;
            o.pFrom = n.as_ptr();
            // si no cabe en la papelera, Windows pregunta antes de borrarlo del todo
            o.fFlags = (sh::FOF_ALLOWUNDO | sh::FOF_NOCONFIRMATION | sh::FOF_SILENT | sh::FOF_NOERRORUI | sh::FOF_WANTNUKEWARNING) as u16;
            (sh::SHFileOperationW(&mut o), o.fAnyOperationsAborted != 0)
        };
        if r != 0 || no || p.exists() { Err(Error::new("Windows no ha podido moverlo a la papelera")) } else { Ok(()) }
    }
    fn quitar_programa(&self) -> Result<()> {
        olvidar_enlaces();
        // el programa no puede quitarse a sí mismo mientras está abierto: lo hace un guion en cuanto se cierra
        let guion = "Wait-Process -Id ([int]$env:NOVA_PID) -Timeout 60 -ErrorAction SilentlyContinue;$w=New-Object -ComObject WScript.Shell;$l=Join-Path $w.SpecialFolders.Item('Desktop') 'Nova Launcher Rust.lnk';\
            if((Test-Path -LiteralPath $l) -and ($w.CreateShortcut($l).TargetPath -eq $env:NOVA_EXE)){Remove-Item -LiteralPath $l};Add-Type -AssemblyName Microsoft.VisualBasic;\
            [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($env:NOVA_EXE,'OnlyErrorDialogs','SendToRecycleBin')";
        sistema::orden(Path::new("powershell.exe")).args(["-NoProfile", "-NonInteractive", "-Command", guion]).env("NOVA_EXE", std::env::current_exe()?).env("NOVA_PID", std::process::id().to_string()).spawn()?;
        self.ev(Ev::Salir);
        Ok(())
    }
    fn traducir(&self, s: &str) -> String {
        crate::idioma::t_hilo(s)
    }
    fn idioma(&self) -> String {
        crate::idioma::actual().into()
    }
    fn acceso_directo(&self) -> Result<bool> {
        let exe = std::env::current_exe()?;
        // la ruta viaja como variable de entorno: nada que escapar dentro del guion
        let guion = "$w=New-Object -ComObject WScript.Shell;$a=$w.CreateShortcut((Join-Path $w.SpecialFolders.Item('Desktop') 'Nova Launcher Rust.lnk'));$a.TargetPath=$env:NOVA_EXE;$a.WorkingDirectory=(Split-Path $env:NOVA_EXE);$a.Save()";
        Ok(sistema::orden(Path::new("powershell.exe")).args(["-NoProfile", "-NonInteractive", "-Command", guion]).env("NOVA_EXE", exe).status()?.success())
    }
    fn reiniciar(&self, args: Vec<String>) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(args).arg(format!("--tras={}", std::process::id())).spawn();
        }
        self.ev(Ev::Salir);
    }
}

/// Aviso de Windows desde un icono temporal junto al reloj.
fn globo(titulo: &str, texto: &str) {
    let copiar = |d: &mut [u16], s: &str| {
        let n = d.len() - 1;
        for (a, b) in d.iter_mut().zip(s.encode_utf16().take(n)) {
            *a = b;
        }
    };
    // SAFETY: estructura de datos simple puesta a cero y con su tamaño, como pide la función; la ventana existe mientras viva el programa.
    unsafe {
        let mut d: sh::NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = std::mem::size_of::<sh::NOTIFYICONDATAW>() as u32;
        d.hWnd = HWND.load(SeqCst) as _;
        d.uID = 1;
        d.uFlags = sh::NIF_ICON | sh::NIF_INFO | sh::NIF_TIP;
        d.hIcon = wm::LoadIconW(windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()), 1 as PCWSTR);
        d.dwInfoFlags = sh::NIIF_USER;
        copiar(&mut d.szTip, "Nova Launcher Rust");
        copiar(&mut d.szInfoTitle, titulo);
        copiar(&mut d.szInfo, texto);
        sh::Shell_NotifyIconW(sh::NIM_ADD, &d);
        std::thread::sleep(std::time::Duration::from_secs(9));
        sh::Shell_NotifyIconW(sh::NIM_DELETE, &d);
    }
}

// ---- enlaces nova:// ----
const CLASE: &str = "Software\\Classes\\nova";
fn leer_reg(k: &str, v: &str) -> Option<String> {
    let (k, v, mut b) = (ancho(k), ancho(v), [0u16; 1024]);
    let mut n = 2048u32;
    // SAFETY: cadenas acabadas en cero y un hueco del tamaño que se indica.
    let r = unsafe { rg::RegGetValueW(rg::HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), rg::RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr().cast(), &mut n) };
    (r == 0).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1).min(1024)]))
}
fn poner_reg(k: &str, v: &str, x: &str) {
    let (k, v, x) = (ancho(k), ancho(v), ancho(x));
    // SAFETY: cadenas acabadas en cero, con su tamaño en bytes.
    unsafe { rg::RegSetKeyValueW(rg::HKEY_CURRENT_USER, k.as_ptr(), v.as_ptr(), rg::REG_SZ, x.as_ptr().cast(), (x.len() * 2) as u32) };
}
/// Programa que abre hoy los enlaces `nova://`.
fn dueno() -> Option<PathBuf> {
    let c = leer_reg(&format!("{CLASE}\\shell\\open\\command"), "")?;
    Some(PathBuf::from(c.strip_prefix('"')?.split('"').next()?))
}
/// Los modpacks compartidos se abren con este programa, salvo que ya los abra otro (el Nova Launcher original, por ejemplo).
pub fn abrir_enlaces() {
    let Ok(exe) = std::env::current_exe() else { return };
    let d = dueno();
    if d.as_ref().is_some_and(|d| *d == exe || d.is_file() && leer_reg(CLASE, "NovaRust").is_none()) {
        return;
    }
    poner_reg(CLASE, "", "URL:Nova Launcher");
    poner_reg(CLASE, "URL Protocol", "");
    poner_reg(CLASE, "NovaRust", "1");
    poner_reg(&format!("{CLASE}\\shell\\open\\command"), "", &format!("\"{}\" \"%1\"", exe.display()));
}
fn olvidar_enlaces() {
    if leer_reg(CLASE, "NovaRust").is_some() && dueno() == std::env::current_exe().ok() {
        let k = ancho(CLASE);
        // SAFETY: cadena acabada en cero; solo se borra lo que creó este programa.
        unsafe { rg::RegDeleteTreeW(rg::HKEY_CURRENT_USER, k.as_ptr()) };
    }
}

/// Una sola copia por carpeta de datos. Si ya hay otra abierta, le pide que se muestre y devuelve `false`.
pub fn unica(root: &Path, enlace: Option<&str>) -> Option<HANDLE> {
    let clave = nova_core::datos::sha1_hex(root.to_string_lossy().to_lowercase().as_bytes());
    let n = ancho(&format!("Local\\NovaLauncherRust-{clave}"));
    // SAFETY: nombre acabado en cero; el identificador se conserva hasta que el programa termina.
    unsafe {
        let h = th::CreateEventW(std::ptr::null(), 0, 0, n.as_ptr());
        if !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Some(e) = enlace {
                let _ = std::fs::write(root.join(ENLACE), e);
            }
            wm::AllowSetForegroundWindow(wm::ASFW_ANY);
            th::SetEvent(h);
            CloseHandle(h);
            return None;
        }
        Some(h)
    }
}
/// Espera los avisos de otras copias del programa.
pub fn escuchar(h: HANDLE, proxy: EventLoopProxy<Ev>) {
    if h.is_null() {
        return;
    }
    let h = h as isize;
    std::thread::spawn(move || {
        // SAFETY: el evento no se cierra nunca.
        while unsafe { th::WaitForSingleObject(h as HANDLE, th::INFINITE) } == 0 {
            if proxy.send_event(Ev::Mostrar).is_err() {
                break;
            }
        }
    });
}

/// Abre un archivo como memoria compartida con el resto de programas: las tipografías de Windows no cuentan como memoria propia.
pub fn mapear(f: &Path) -> Option<&'static [u8]> {
    let n = ancho(&f.to_string_lossy());
    // SAFETY: solo lectura sobre un archivo que no puede cambiar mientras está abierto (no se comparte la escritura); la vista no se libera, así que la referencia es válida siempre.
    unsafe {
        let h = fs::CreateFileW(n.as_ptr(), 0x8000_0000, fs::FILE_SHARE_READ, std::ptr::null(), fs::OPEN_EXISTING, 0, null_mut());
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut tam = 0i64;
        let ok = fs::GetFileSizeEx(h, &mut tam) != 0 && tam > 0;
        let m = if ok { mem::CreateFileMappingW(h, std::ptr::null(), mem::PAGE_READONLY, 0, 0, std::ptr::null()) } else { null_mut() };
        CloseHandle(h);
        if m.is_null() {
            return None;
        }
        let v = mem::MapViewOfFile(m, mem::FILE_MAP_READ, 0, 0, 0);
        CloseHandle(m);
        if v.Value.is_null() { None } else { Some(std::slice::from_raw_parts(v.Value as *const u8, tam as usize)) }
    }
}
pub fn mensaje(t: &str) {
    let (a, b) = (ancho(t), ancho("Nova Launcher Rust"));
    // SAFETY: cadenas acabadas en cero.
    unsafe { wm::MessageBoxW(null_mut(), a.as_ptr(), b.as_ptr(), wm::MB_ICONERROR) };
}
