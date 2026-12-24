//! Vídeo con lo que trae Windows (Media Foundation y la captura de ventanas): sin códecs ni programas añadidos.
//!
//! Todo aquí son llamadas COM. Los objetos se quedan en el hilo que los crea y se liberan solos al soltarlos.
#![allow(unsafe_code)]
use crate::error::{Error, Result};
use image::RgbImage;
use std::path::Path;
use windows::core::{Interface, HSTRING};
use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11 as d3d;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation as mf;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging as wm;

impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Error::new(format!("Windows no ha podido con el vídeo ({:#010x})", e.code().0))
    }
}
const VIDEO: u32 = mf::MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
/// Unidad de tiempo de Media Foundation: 100 ns.
const SEGUNDO: f64 = 10_000_000.0;

/// Media Foundation en marcha mientras exista.
struct Mf(bool);
impl Mf {
    fn abrir() -> Result<Mf> {
        // SAFETY: cada arranque se empareja con su cierre en `drop`, en el mismo hilo.
        unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let m = Mf(com);
            mf::MFStartup(mf::MF_VERSION, mf::MFSTARTUP_LITE)?;
            Ok(m)
        }
    }
}
impl Drop for Mf {
    fn drop(&mut self) {
        // SAFETY: empareja lo que hizo `abrir`.
        unsafe {
            let _ = mf::MFShutdown();
            if self.0 {
                CoUninitialize();
            }
        }
    }
}

/// Lee las imágenes de un vídeo en orden.
pub struct Video {
    // los campos se sueltan en orden: el lector antes que Media Foundation
    lector: mf::IMFSourceReader,
    espera: Option<(f64, mf::IMFSample)>,
    alguna: bool,
    pub dura: f64,
    _mf: Mf,
}
impl Video {
    pub fn abrir(f: &Path) -> Result<Video> {
        let m = Mf::abrir()?;
        // SAFETY: llamadas COM con punteros que viven durante cada llamada.
        unsafe {
            let mut a = None;
            mf::MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or_else(|| Error::new("Windows no ha podido abrir el vídeo"))?;
            a.SetUINT32(&mf::MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let abrir = || -> windows::core::Result<_> {
                let l = mf::MFCreateSourceReaderFromURL(&HSTRING::from(f.as_os_str()), &a)?;
                l.SetStreamSelection(mf::MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
                l.SetStreamSelection(VIDEO, true)?;
                let t = mf::MFCreateMediaType()?;
                t.SetGUID(&mf::MF_MT_MAJOR_TYPE, &mf::MFMediaType_Video)?;
                t.SetGUID(&mf::MF_MT_SUBTYPE, &mf::MFVideoFormat_RGB32)?;
                l.SetCurrentMediaType(VIDEO, None, &t)?;
                Ok(l)
            };
            let lector = abrir().map_err(|_| Error::new("Windows no puede leer este vídeo: prueba con un MP4"))?;
            let dura = lector.GetPresentationAttribute(mf::MF_SOURCE_READER_MEDIASOURCE.0 as u32, &mf::MF_PD_DURATION).ok().and_then(|v| u64::try_from(&v).ok()).unwrap_or(0) as f64 / SEGUNDO;
            Ok(Video { lector, espera: None, alguna: false, dura, _mf: m })
        }
    }
    fn siguiente(&mut self) -> Result<bool> {
        for _ in 0..10_000 {
            let (mut marcas, mut t, mut s) = (0u32, 0i64, None);
            // SAFETY: Windows rellena las tres variables.
            unsafe { self.lector.ReadSample(VIDEO, 0, None, Some(&mut marcas), Some(&mut t), Some(&mut s))? };
            if let Some(s) = s {
                self.espera = Some((t as f64 / SEGUNDO, s));
                return Ok(true);
            }
            if marcas & mf::MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(false);
            }
        }
        Ok(false)
    }
    /// La imagen que se ve en el segundo `t`, si es distinta de la última que se devolvió.
    pub fn hasta(&mut self, t: f64) -> Result<Option<RgbImage>> {
        let mut o = None;
        loop {
            if self.espera.is_none() && !self.siguiente()? {
                break;
            }
            // la primera siempre vale: hay vídeos que no empiezan en cero
            if self.espera.as_ref().is_some_and(|x| x.0 <= t + 0.001) || (!self.alguna && o.is_none()) {
                o = self.espera.take().map(|x| x.1);
                self.alguna = true;
            } else {
                break;
            }
        }
        o.map(|s| self.imagen(&s)).transpose()
    }
    fn imagen(&self, s: &mf::IMFSample) -> Result<RgbImage> {
        // SAFETY: solo se lee la memoria entre `Lock` y `Unlock`, dentro del tamaño que da Windows.
        unsafe {
            let t = self.lector.GetCurrentMediaType(VIDEO)?;
            let d = t.GetUINT64(&mf::MF_MT_FRAME_SIZE)?;
            let (w, h) = ((d >> 32) as usize, (d & 0xffff_ffff) as usize);
            let paso = t.GetUINT32(&mf::MF_MT_DEFAULT_STRIDE).map_or(w as isize * 4, |x| x as i32 as isize);
            let b = s.ConvertToContiguousBuffer()?;
            let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
            b.Lock(&mut p, None, Some(&mut n))?;
            let v = std::slice::from_raw_parts(p, n as usize);
            let fila = paso.unsigned_abs();
            let mut o = Vec::with_capacity(w * h * 3);
            let cabe = w > 0 && fila >= w * 4 && v.len() >= fila * h.saturating_sub(1) + w * 4;
            if cabe {
                for y in 0..h {
                    let y = if paso < 0 { h - 1 - y } else { y } * fila;
                    for c in v[y..y + w * 4].as_chunks::<4>().0 {
                        o.extend([c[2], c[1], c[0]]);
                    }
                }
            }
            b.Unlock()?;
            RgbImage::from_raw(w as u32, h as u32, o).filter(|_| cabe).ok_or_else(|| Error::new("El vídeo tiene un formato que no se puede leer"))
        }
    }
}

/// Escribe un MP4 (H.264, sin sonido) con el codificador de la tarjeta gráfica si lo hay.
pub struct Mp4 {
    escritor: mf::IMFSinkWriter,
    pista: u32,
    ult: i64,
    tam: (u32, u32),
    _mf: Mf,
}
impl Mp4 {
    pub fn crear(f: &Path, w: u32, h: u32, fps: u32, bits: u32) -> Result<Mp4> {
        let m = Mf::abrir()?;
        // SAFETY: llamadas COM con punteros que viven durante cada llamada.
        unsafe {
            let mut a = None;
            mf::MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or_else(|| Error::new("Windows no ha podido crear el vídeo"))?;
            a.SetUINT32(&mf::MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            let e = mf::MFCreateSinkWriterFromURL(&HSTRING::from(f.as_os_str()), None, &a)?;
            let tipo = |sub| -> windows::core::Result<_> {
                let t = mf::MFCreateMediaType()?;
                t.SetGUID(&mf::MF_MT_MAJOR_TYPE, &mf::MFMediaType_Video)?;
                t.SetGUID(&mf::MF_MT_SUBTYPE, sub)?;
                t.SetUINT32(&mf::MF_MT_INTERLACE_MODE, mf::MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT64(&mf::MF_MT_FRAME_SIZE, u64::from(w) << 32 | u64::from(h))?;
                t.SetUINT64(&mf::MF_MT_FRAME_RATE, u64::from(fps) << 32 | 1)?;
                t.SetUINT64(&mf::MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
                Ok(t)
            };
            let s = tipo(&mf::MFVideoFormat_H264)?;
            s.SetUINT32(&mf::MF_MT_AVG_BITRATE, bits)?;
            let pista = e.AddStream(&s)?;
            let i = tipo(&mf::MFVideoFormat_RGB32)?;
            i.SetUINT32(&mf::MF_MT_DEFAULT_STRIDE, w * 4)?;
            e.SetInputMediaType(pista, &i, None)?;
            e.BeginWriting()?;
            Ok(Mp4 { escritor: e, pista, ult: -1, tam: (w, h), _mf: m })
        }
    }
    /// `bgra`: ancho × alto × 4, de arriba abajo. `t` en segundos.
    pub fn poner(&mut self, bgra: &[u8], t: f64, dura: f64) -> Result<()> {
        let n = self.tam.0 as usize * self.tam.1 as usize * 4;
        let t = ((t * SEGUNDO) as i64).max(self.ult + 1);
        if bgra.len() != n {
            return Err(Error::new("imagen de otro tamaño"));
        }
        self.ult = t;
        // SAFETY: se copian exactamente `n` bytes en un bloque de `n` bytes recién creado.
        unsafe {
            let b = mf::MFCreateMemoryBuffer(n as u32)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), p, n);
            b.Unlock()?;
            b.SetCurrentLength(n as u32)?;
            let s = mf::MFCreateSample()?;
            s.AddBuffer(&b)?;
            s.SetSampleTime(t)?;
            s.SetSampleDuration((dura * SEGUNDO) as i64)?;
            self.escritor.WriteSample(self.pista, &s)?;
        }
        Ok(())
    }
    pub fn acabar(self) -> Result<()> {
        // SAFETY: se cierra una sola vez, con todas las imágenes ya escritas.
        unsafe { Ok(self.escritor.Finalize()?) }
    }
}

/// La ventana visible más grande de un proceso.
pub fn ventana_de(pid: u32) -> Option<isize> {
    struct Busca(u32, isize, i64);
    // SAFETY: Windows llama a esta función solo mientras dura `EnumWindows`, con el puntero que se le dio.
    unsafe extern "system" fn ver(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let b = &mut *(l.0 as *mut Busca);
        let (mut p, mut r) = (0u32, RECT::default());
        wm::GetWindowThreadProcessId(h, Some(&mut p));
        if p == b.0 && wm::IsWindowVisible(h).as_bool() && wm::GetWindowRect(h, &mut r).is_ok() {
            let a = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
            if a > b.2 {
                (b.1, b.2) = (h.0 as isize, a);
            }
        }
        true.into()
    }
    let mut b = Busca(pid, 0, 10_000);
    // SAFETY: `b` vive hasta que la función vuelve.
    unsafe { wm::EnumWindows(Some(ver), LPARAM(&mut b as *mut Busca as isize)).ok()? };
    (b.1 != 0).then_some(b.1)
}

/// Imágenes de una ventana, aunque esté tapada por otras.
pub struct Captura {
    sesion: GraphicsCaptureSession,
    cola: Direct3D11CaptureFramePool,
    dev: d3d::ID3D11Device,
    ctx: d3d::ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    copia: Option<(d3d::ID3D11Texture2D, u32, u32)>,
    tam: SizeInt32,
}
impl Captura {
    pub fn abrir(hwnd: isize) -> Result<Captura> {
        // SAFETY: llamadas COM con punteros que viven durante cada llamada; una ventana que ya no existe devuelve un error.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let (mut dev, mut ctx) = (None, None);
            d3d::D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), d3d::D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, d3d::D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
            let (Some(dev), Some(ctx)) = (dev, ctx) else { return Err(Error::new("sin tarjeta gráfica")) };
            let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;
            let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(HWND(hwnd as _))?;
            let tam = item.Size()?;
            let cola = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, tam)?;
            let sesion = cola.CreateCaptureSession(&item)?;
            // en Windows 10 no se puede quitar el borde: se graba igual
            let _ = sesion.SetIsBorderRequired(false);
            sesion.StartCapture()?;
            Ok(Captura { sesion, cola, dev, ctx, winrt, copia: None, tam })
        }
    }
    /// Copia la última imagen, reducida a `w`×`h`, en `o`. Falso si la ventana no ha pintado nada nuevo.
    pub fn leer(&mut self, w: usize, h: usize, o: &mut Vec<u8>) -> Result<bool> {
        let mut ult = None;
        while let Ok(f) = self.cola.TryGetNextFrame() {
            ult = Some(f);
        }
        let Some(f) = ult else { return Ok(false) };
        // SAFETY: la textura copiada se lee solo entre `Map` y `Unmap`, sin pasarse de su ancho y alto.
        unsafe {
            let t: d3d::ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            let mut d = d3d::D3D11_TEXTURE2D_DESC::default();
            t.GetDesc(&mut d);
            if self.copia.as_ref().is_none_or(|c| (c.1, c.2) != (d.Width, d.Height)) {
                let e = d3d::D3D11_TEXTURE2D_DESC { Usage: d3d::D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: d3d::D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..d };
                let mut c = None;
                self.dev.CreateTexture2D(&e, None, Some(&mut c))?;
                self.copia = c.map(|c| (c, d.Width, d.Height));
            }
            let Some((c, _, _)) = &self.copia else { return Ok(false) };
            self.ctx.CopyResource(c, &t);
            // lo que ocupa de verdad la ventana dentro de la textura
            let n = f.ContentSize()?;
            let (cw, ch) = ((n.Width.max(1) as usize).min(d.Width as usize), (n.Height.max(1) as usize).min(d.Height as usize));
            let mut m = d3d::D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(c, 0, d3d::D3D11_MAP_READ, 0, Some(&mut m))?;
            let paso = m.RowPitch as usize;
            let v = std::slice::from_raw_parts(m.pData as *const u8, paso * (d.Height as usize - 1) + d.Width as usize * 4);
            reducir(v, paso, cw, ch, w, h, o);
            self.ctx.Unmap(c, 0);
            if (n.Width, n.Height) != (self.tam.Width, self.tam.Height) && n.Width > 0 && n.Height > 0 {
                self.tam = n;
                self.cola.Recreate(&self.winrt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, n)?;
            }
        }
        Ok(true)
    }
    pub fn tamano(&self) -> (u32, u32) {
        (self.tam.Width.max(1) as u32, self.tam.Height.max(1) as u32)
    }
}
impl Drop for Captura {
    fn drop(&mut self) {
        let _ = self.sesion.Close();
        let _ = self.cola.Close();
    }
}
/// Reduce una imagen BGRA promediando cuatro puntos por píxel: rápido y sin dientes de sierra.
fn reducir(v: &[u8], paso: usize, w: usize, h: usize, nw: usize, nh: usize, o: &mut Vec<u8>) {
    o.clear();
    o.reserve(nw * nh * 4);
    let xs: Vec<(usize, usize)> = (0..nw).map(|x| (((4 * x + 1) * w / (4 * nw)) * 4, ((4 * x + 3) * w / (4 * nw)) * 4)).collect();
    for y in 0..nh {
        let (a, b) = (&v[((4 * y + 1) * h / (4 * nh)) * paso..], &v[((4 * y + 3) * h / (4 * nh)) * paso..]);
        for &(i, j) in &xs {
            for k in 0..3 {
                o.push(((u16::from(a[i + k]) + u16::from(a[j + k]) + u16::from(b[i + k]) + u16::from(b[j + k])) >> 2) as u8);
            }
            o.push(255);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mp4_ida_y_vuelta() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("a.mp4");
        let mut m = Mp4::crear(&f, 320, 180, 30, 2_000_000).unwrap();
        for i in 0..90 {
            // rojo el primer segundo, azul después
            let c = if i < 30 { [0, 0, 220, 255] } else { [220, 0, 0, 255] };
            m.poner(&c.repeat(320 * 180), f64::from(i) / 30.0, 1.0 / 30.0).unwrap();
        }
        m.acabar().unwrap();
        let mut v = Video::abrir(&f).unwrap();
        assert!((v.dura - 3.0).abs() < 0.2, "{}", v.dura);
        let a = v.hasta(0.0).unwrap().unwrap();
        assert_eq!(a.dimensions(), (320, 180));
        assert!(a.get_pixel(100, 90)[0] > 150 && a.get_pixel(100, 90)[2] < 90, "{:?}", a.get_pixel(100, 90));
        let b = v.hasta(2.0).unwrap().unwrap();
        assert!(b.get_pixel(100, 90)[2] > 150 && b.get_pixel(100, 90)[0] < 90, "{:?}", b.get_pixel(100, 90));
        // y convertido a fondo del menú
        let n = d.path().join("a.nvb");
        crate::nvb::convertir(&f, &n, true, &|_| ()).unwrap();
        let b = std::fs::read(&n).unwrap();
        assert_eq!((&b[..4], u32::from_le_bytes([b[4], b[5], b[6], b[7]])), (&b"NVB1"[..], 30), "3 s a 15 por segundo, menos 1 s de fundido");
        assert!(Video::abrir(&d.path().join("no.mp4")).is_err());
    }
    #[test]
    fn reducir_no_se_sale() {
        let mut o = vec![];
        reducir(&[9; 7 * 4 * 5], 28, 7, 5, 16, 9, &mut o);
        assert_eq!((o.len(), o[0], o[3]), (16 * 9 * 4, 9, 255));
    }
}
