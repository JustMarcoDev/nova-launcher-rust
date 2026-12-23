//! Error único del núcleo: un mensaje en español listo para enseñar y dos señales que cambian qué se hace con él.
use std::fmt;

#[derive(Debug, Clone, Default)]
pub struct Error {
    pub msg: String,
    /// La persona canceló la descarga: no es un fallo y no se guarda informe.
    pub cancelado: bool,
    /// Código HTTP si el servidor respondió con error.
    pub http: Option<u16>,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn new(msg: impl Into<String>) -> Self {
        Error { msg: msg.into(), ..Default::default() }
    }
    pub fn cancelado() -> Self {
        Error { msg: "Descarga cancelada".into(), cancelado: true, http: None }
    }
    pub fn http(code: u16) -> Self {
        Error { msg: format!("HTTP {code}"), cancelado: false, http: Some(code) }
    }
    /// Añade contexto delante del mensaje sin perder las señales.
    pub fn con(mut self, antes: &str) -> Self {
        self.msg = format!("{antes}: {}", self.msg);
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}
impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        Error::new(match e.kind() {
            K::PermissionDenied => format!("Windows no deja usar un archivo: puede estar abierto o bloqueado por el antivirus ({e})"),
            K::StorageFull => "No queda espacio en el disco".to_string(),
            _ => format!("Error de archivo: {e}"),
        })
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::new(format!("Datos no válidos: {e}"))
    }
}
impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::new(format!("No se pudo leer el archivo comprimido: {e}"))
    }
}
impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        if let Some(s) = e.status() {
            return Error::http(s.as_u16());
        }
        let host = e.url().and_then(|u| u.host_str()).unwrap_or("el servidor").to_string();
        let motivo = if e.is_timeout() { " (tardó demasiado)" } else if e.is_decode() { " (respuesta no válida)" } else { "" };
        Error::new(format!("No se pudo conectar con {host}{motivo}"))
    }
}

#[macro_export]
macro_rules! bail {
    ($($t:tt)*) => { return Err($crate::error::Error::new(format!($($t)*))) };
}
