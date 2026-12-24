//! Lo que depende de Windows: cifrado del usuario (DPAPI), memoria, disco, gráficas y prioridad.
use serde_json::{json, Value};
use std::path::Path;

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::*;

    pub fn wide(p: &std::path::Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(Some(0)).collect()
    }
    /// Cifra (o descifra) con la clave de la sesión de Windows: otra persona u otro PC no pueden leerlo.
    pub fn dpapi(b: &[u8], cifrar: bool) -> Option<Vec<u8>> {
        let e = CRYPT_INTEGER_BLOB { cbData: u32::try_from(b.len()).ok()?, pbData: b.as_ptr() as *mut u8 };
        let mut s = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: `e` apunta a `b`, vivo durante la llamada y que Windows no modifica; `s` lo reserva Windows y se copia y libera aquí.
        unsafe {
            let ok = if cifrar {
                CryptProtectData(&e, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut s)
            } else {
                CryptUnprotectData(&e, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut s)
            };
            if ok == 0 || s.pbData.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(s.pbData, s.cbData as usize).to_vec();
            LocalFree(s.pbData as _);
            Some(v)
        }
    }
}

pub fn cifrar(b: &[u8]) -> Option<Vec<u8>> {
    #[cfg(windows)]
    return win::dpapi(b, true);
    #[cfg(not(windows))]
    {
        let _ = b;
        None
    }
}
pub fn descifrar(b: &[u8]) -> Option<Vec<u8>> {
    #[cfg(windows)]
    return win::dpapi(b, false);
    #[cfg(not(windows))]
    {
        let _ = b;
        None
    }
}

/// (memoria total, memoria libre) en bytes.
pub fn memoria() -> (u64, u64) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::*;
        // SAFETY: estructura simple a cero con su tamaño puesto, como pide la API.
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                return (m.ullTotalPhys, m.ullAvailPhys);
            }
        }
    }
    (8 << 30, 4 << 30)
}
pub fn ram_total_gb() -> u64 {
    ((memoria().0 as f64 / 1073741824.0).round() as u64).max(1)
}

pub fn disco_libre(p: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let mut libre = 0u64;
        let w = win::wide(p);
        // SAFETY: `w` termina en cero y `libre` es un u64 válido.
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut libre, std::ptr::null_mut(), std::ptr::null_mut()) };
        if ok != 0 {
            return Some(libre);
        }
    }
    let _ = p;
    None
}

/// Fecha y hora locales: (año, mes, día, hora, minuto, segundo).
pub fn hora() -> (u16, u16, u16, u16, u16, u16) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        // SAFETY: Windows rellena la estructura entera.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    (2000, 1, 1, 0, 0, 0)
}
/// «2026-12-23-18-05-09», para nombres de archivo que se ordenan solos.
/// Hora local de un momento en milisegundos: (año, mes, día, hora, minuto, segundo).
pub fn hora_de(ms: u64) -> (u16, u16, u16, u16, u16, u16) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
        let n = ms * 10_000 + 116_444_736_000_000_000;
        // SAFETY: Windows rellena las dos estructuras; si falla quedan a cero.
        let t = unsafe {
            let (mut u, mut t) = (std::mem::zeroed(), std::mem::zeroed());
            FileTimeToSystemTime(&FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }, &mut u);
            SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut t);
            t
        };
        (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        let _ = ms;
        (2000, 1, 1, 0, 0, 0)
    }
}
/// Días desde 1970 de una fecha del calendario.
pub fn dia(a: i64, m: i64, d: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let (e, m) = (a.div_euclid(400), (m + 9) % 12);
    let y = a - e * 400;
    e * 146_097 + y * 365 + y / 4 - y / 100 + (153 * m + 2) / 5 + d - 1 - 719_468
}
/// ¿Portátil funcionando con la batería?
pub fn en_bateria() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::GetSystemPowerStatus;
        // SAFETY: Windows rellena la estructura.
        unsafe {
            let mut s = std::mem::zeroed();
            GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0
        }
    }
    #[cfg(not(windows))]
    false
}
pub fn procesador() -> String {
    #[cfg(windows)]
    {
        winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").and_then(|k| k.get_value::<String, _>("ProcessorNameString")).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
    }
    #[cfg(not(windows))]
    String::new()
}

pub fn sello() -> String {
    let h = hora();
    format!("{}-{:02}-{:02}-{:02}-{:02}-{:02}", h.0, h.1, h.2, h.3, h.4, h.5)
}

/// Programa sin ventana negra de consola.
pub fn orden(exe: &Path) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// «Por encima de lo normal» para el juego. Nunca alta ni tiempo real; si falla, da igual.
pub fn subir_prioridad(pid: u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::*;
        // SAFETY: el identificador se comprueba y se cierra.
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if !h.is_null() {
                SetPriorityClass(h, ABOVE_NORMAL_PRIORITY_CLASS);
                CloseHandle(h);
            }
        }
    }
    let _ = pid;
}

/// Espera a que termine un proceso (el launcher anterior, al reiniciarse).
pub fn terminar(pid: u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
        // SAFETY: el identificador se comprueba y se cierra aquí mismo.
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                TerminateProcess(h, 0);
                CloseHandle(h);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}
pub fn esperar_proceso(pid: u32, ms: u32) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::*;
        // SAFETY: el identificador se comprueba y se cierra.
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                WaitForSingleObject(h, ms);
                CloseHandle(h);
            }
        }
    }
    let _ = (pid, ms);
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grafica {
    pub nombre: String,
    pub integrada: bool,
}
fn es_integrada(n: &str) -> bool {
    let n = n.to_lowercase();
    if ["rtx", "gtx", "radeon rx", "arc a", "arc b", "quadro"].iter().any(|x| n.contains(x)) {
        return false;
    }
    ["intel", "uhd", "iris", "vega", "radeon(tm) graphics", "radeon graphics", "radeon(tm)"].iter().any(|x| n.contains(x))
}
pub fn graficas() -> Vec<Grafica> {
    #[allow(unused_mut)]
    let mut out: Vec<Grafica> = vec![];
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}") {
            for n in k.enum_keys().flatten().filter(|n| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit())) {
                let Ok(s) = k.open_subkey(&n) else { continue };
                let Ok(d) = s.get_value::<String, _>("DriverDesc") else { continue };
                // solo tarjetas de verdad (PCI): fuera adaptadores virtuales y el básico de Windows
                let pci = s.get_value::<String, _>("MatchingDeviceId").is_ok_and(|i| i.to_lowercase().starts_with("pci"));
                if pci && !out.iter().any(|g| g.nombre == d) {
                    out.push(Grafica { integrada: es_integrada(&d), nombre: d });
                }
            }
        }
    }
    out
}

/// Pide a Windows que use (o deje de usar) la tarjeta potente para un ejecutable. Es el mismo ajuste que Configuración → Pantalla → Gráficos.
pub fn preferir_dedicada(exe: &Path, si: bool) {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        if let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\DirectX\UserGpuPreferences") {
            if si {
                let _ = k.set_value(exe.as_os_str(), &"GpuPreference=2;");
            } else {
                let _ = k.delete_value(exe.as_os_str());
            }
        }
    }
    let _ = (exe, si);
}

/// RAM recomendada por número de mods; nunca más de la mitad de la del PC.
pub fn ram_recomendada(mods: usize, total_gb: u64) -> u64 {
    let n = mods as f64;
    let r = if mods < 30 { 3.0 } else if mods <= 100 { 4.0 + ((n - 30.0) / 70.0 * 2.0).round() } else { 6.0 + ((n - 100.0) / 50.0).round().min(2.0) };
    let tope = (total_gb / 2).max(2);
    (r as u64).min(tope).max(2)
}
pub fn veredicto_ram(asignada: u64, rec: u64) -> &'static str {
    if asignada >= rec + 3 && asignada as f64 >= rec as f64 * 1.6 {
        "high"
    } else if asignada > 0 && asignada + 2 <= rec {
        "low"
    } else {
        ""
    }
}

/// Ajustes de vídeo del primer arranque de una instancia, según el PC.
pub fn video_inicial(ram_gb: u64, g: &[Grafica]) -> Value {
    let dedicada = g.iter().any(|x| !x.integrada);
    let nivel = if g.is_empty() { if ram_gb <= 4 { 0 } else { 1 } } else if !dedicada || ram_gb <= 4 { 0 } else if ram_gb >= 16 { 2 } else { 1 };
    match nivel {
        0 => json!({"renderDistance": 8, "simulationDistance": 6, "graphicsMode": 0, "ao": false, "biomeBlendRadius": 1}),
        1 => json!({"renderDistance": 12, "simulationDistance": 10, "graphicsMode": 1, "ao": true, "biomeBlendRadius": 3}),
        _ => json!({"renderDistance": 16, "simulationDistance": 12, "graphicsMode": 1, "ao": true, "biomeBlendRadius": 5}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ram() {
        assert_eq!(ram_recomendada(0, 16), 3);
        assert_eq!(ram_recomendada(100, 32), 6);
        assert_eq!(ram_recomendada(300, 32), 8);
        assert_eq!(ram_recomendada(300, 8), 4, "nunca más de la mitad");
        assert_eq!(veredicto_ram(12, 4), "high");
        assert_eq!(veredicto_ram(2, 6), "low");
        assert_eq!(veredicto_ram(4, 4), "");
    }
    #[test]
    fn clasifica_graficas() {
        assert!(es_integrada("Intel(R) UHD Graphics 770"));
        assert!(es_integrada("AMD Radeon(TM) Graphics"));
        assert!(!es_integrada("NVIDIA GeForce RTX 3060"));
        assert!(!es_integrada("AMD Radeon RX 6700 XT"));
        assert!(!es_integrada("Intel(R) Arc A770"));
    }
    #[cfg(windows)]
    #[test]
    fn dpapi_ida_y_vuelta() {
        let c = cifrar(b"secreto").unwrap();
        assert_ne!(c, b"secreto");
        assert_eq!(descifrar(&c).unwrap(), b"secreto");
        assert!(descifrar(b"basura").is_none());
        assert!(memoria().0 > 0);
        assert!(disco_libre(Path::new("C:\\")).unwrap() > 0);
    }
}
