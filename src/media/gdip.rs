//! Decodificación de PNG, JPG y GIF con GDI+ (cargado bajo demanda, API plana).

// Las funciones se obtienen con `GetProcAddress`; el tipo de cada campo da la firma.
#![allow(clippy::missing_transmute_annotations)]

use super::{proc, Frame, DEFAULT_DELAY};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::core::GUID;

const OK: i32 = 0;
/// `PixelFormat32bppPARGB`: BGRA de 32 bits con alfa premultiplicado.
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
const IMAGE_LOCK_MODE_READ: u32 = 1;
const PROPERTY_TAG_FRAME_DELAY: u32 = 0x5100;
const FRAME_DIMENSION_TIME: GUID = GUID::from_u128(0x6aedbd6d_3fb5_418a_83a6_7f45229dc872);
const FRAME_DIMENSION_PAGE: GUID = GUID::from_u128(0x7462dc86_6180_4c7e_8e3f_ee7333a7a483);
/// Tamaño máximo de un archivo de imagen que se lee en memoria.
const MAX_IMAGE_BYTES: u64 = 256 * 1024 * 1024;

#[repr(C)]
struct StartupInput {
    version: u32,
    callback: usize,
    suppress_thread: i32,
    suppress_codecs: i32,
}

#[repr(C)]
struct BitmapData {
    width: u32,
    height: u32,
    stride: i32,
    format: i32,
    scan0: *mut c_void,
    reserved: usize,
}

#[repr(C)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[repr(C)]
struct PropertyItem {
    id: u32,
    length: u32,
    kind: u16,
    value: *mut c_void,
}

type GpImage = c_void;

struct Api {
    create_from_stream: unsafe extern "system" fn(*mut c_void, *mut *mut GpImage) -> i32,
    dispose: unsafe extern "system" fn(*mut GpImage) -> i32,
    width: unsafe extern "system" fn(*mut GpImage, *mut u32) -> i32,
    height: unsafe extern "system" fn(*mut GpImage, *mut u32) -> i32,
    dimensions_count: unsafe extern "system" fn(*mut GpImage, *mut u32) -> i32,
    dimensions_list: unsafe extern "system" fn(*mut GpImage, *mut GUID, u32) -> i32,
    frame_count: unsafe extern "system" fn(*mut GpImage, *const GUID, *mut u32) -> i32,
    select_frame: unsafe extern "system" fn(*mut GpImage, *const GUID, u32) -> i32,
    property_size: unsafe extern "system" fn(*mut GpImage, u32, *mut u32) -> i32,
    property: unsafe extern "system" fn(*mut GpImage, u32, u32, *mut PropertyItem) -> i32,
    lock: unsafe extern "system" fn(*mut GpImage, *const Rect, u32, i32, *mut BitmapData) -> i32,
    unlock: unsafe extern "system" fn(*mut GpImage, *mut BitmapData) -> i32,
}

/// Carga GDI+ e inicia su sesión la primera vez (la sesión dura lo que el proceso).
fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let f = |name: &str| proc("gdiplus.dll", name);
        type Startup =
            unsafe extern "system" fn(*mut usize, *const StartupInput, *mut c_void) -> i32;
        // SAFETY: firmas de la API plana de GDI+ (gdiplusflat.h); las direcciones vienen de
        // GetProcAddress sobre gdiplus.dll, que no se descarga.
        unsafe {
            let startup: Startup = std::mem::transmute(f("GdiplusStartup")?);
            let mut token = 0usize;
            let input = StartupInput {
                version: 1,
                callback: 0,
                suppress_thread: 0,
                suppress_codecs: 0,
            };
            if startup(&mut token, &input, null_mut()) != OK {
                return None;
            }
            Some(Api {
                create_from_stream: std::mem::transmute(f("GdipCreateBitmapFromStream")?),
                dispose: std::mem::transmute(f("GdipDisposeImage")?),
                width: std::mem::transmute(f("GdipGetImageWidth")?),
                height: std::mem::transmute(f("GdipGetImageHeight")?),
                dimensions_count: std::mem::transmute(f("GdipImageGetFrameDimensionsCount")?),
                dimensions_list: std::mem::transmute(f("GdipImageGetFrameDimensionsList")?),
                frame_count: std::mem::transmute(f("GdipImageGetFrameCount")?),
                select_frame: std::mem::transmute(f("GdipImageSelectActiveFrame")?),
                property_size: std::mem::transmute(f("GdipGetPropertyItemSize")?),
                property: std::mem::transmute(f("GdipGetPropertyItem")?),
                lock: std::mem::transmute(f("GdipBitmapLockBits")?),
                unlock: std::mem::transmute(f("GdipBitmapUnlockBits")?),
            })
        }
    })
    .as_ref()
}

/// `IStream` en memoria (se libera con `Release`).
struct Stream(*mut c_void);

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: puntero COM propio; `Release` es la tercera entrada de la tabla de IUnknown.
        unsafe {
            let vtbl = *(self.0 as *const *const usize);
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*vtbl.add(2));
            release(self.0);
        }
    }
}

/// Imagen GDI+ abierta (el archivo se lee entero en memoria: no queda bloqueado en disco y se
/// puede renombrar o sustituir mientras se muestra).
pub struct Image {
    ptr: *mut GpImage,
    dimension: GUID,
    _stream: Stream,
}

impl Image {
    pub fn open(path: &Path) -> Result<Image, String> {
        let api = api().ok_or("GDI+ unavailable")?;
        let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
        if len > MAX_IMAGE_BYTES {
            return Err("file too large".into());
        }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        // SAFETY: SHCreateMemStream copia los datos; el flujo se libera en Drop. Las llamadas a
        // GDI+ reciben punteros válidos.
        unsafe {
            let stream = windows_sys::Win32::UI::Shell::SHCreateMemStream(
                bytes.as_ptr(),
                bytes.len() as u32,
            );
            if stream.is_null() {
                return Err("memory".into());
            }
            let stream = Stream(stream);
            let mut ptr = null_mut();
            if (api.create_from_stream)(stream.0, &mut ptr) != OK || ptr.is_null() {
                return Err("invalid image".into());
            }
            let mut count = 0;
            let mut dimension = FRAME_DIMENSION_PAGE;
            if (api.dimensions_count)(ptr, &mut count) == OK && count > 0 {
                let mut list = vec![GUID::from_u128(0); count as usize];
                if (api.dimensions_list)(ptr, list.as_mut_ptr(), count) == OK {
                    dimension = list[0];
                }
            }
            Ok(Image {
                ptr,
                dimension,
                _stream: stream,
            })
        }
    }

    pub fn frame_count(&self) -> usize {
        let Some(api) = api() else { return 1 };
        let mut n = 0;
        // SAFETY: imagen válida.
        let ok = unsafe { (api.frame_count)(self.ptr, &self.dimension, &mut n) } == OK;
        if ok {
            (n as usize).max(1)
        } else {
            1
        }
    }

    /// Duración de cada fotograma (`PropertyTagFrameDelay`, centésimas de segundo).
    pub fn delays(&self, frames: usize) -> Vec<Duration> {
        let mut out = vec![DEFAULT_DELAY; frames];
        let Some(api) = api() else { return out };
        if !same_guid(&self.dimension, &FRAME_DIMENSION_TIME) {
            return out;
        }
        // SAFETY: búfer del tamaño que indica GDI+; el valor apunta dentro del mismo búfer.
        unsafe {
            let mut size = 0;
            if (api.property_size)(self.ptr, PROPERTY_TAG_FRAME_DELAY, &mut size) != OK
                || (size as usize) < std::mem::size_of::<PropertyItem>()
            {
                return out;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let item = buf.as_mut_ptr() as *mut PropertyItem;
            if (api.property)(self.ptr, PROPERTY_TAG_FRAME_DELAY, size, item) != OK {
                return out;
            }
            let n = ((*item).length as usize / 4).min(frames);
            let values = (*item).value as *const u32;
            for (i, slot) in out.iter_mut().enumerate().take(n) {
                let cs = values.add(i).read_unaligned();
                // Como los navegadores: 0 o 1 centésima se muestran a 100 ms.
                *slot = if cs <= 1 {
                    DEFAULT_DELAY
                } else {
                    Duration::from_millis(u64::from(cs) * 10)
                };
            }
        }
        out
    }

    pub fn select(&self, index: usize) -> bool {
        let Some(api) = api() else { return false };
        // SAFETY: imagen válida; índice dentro del número de fotogramas.
        unsafe { (api.select_frame)(self.ptr, &self.dimension, index as u32) == OK }
    }

    /// Fotograma actual como [`Frame`] (reducido si supera `max_side`, sin deformarlo).
    pub fn render(&self, max_side: u32) -> Option<Frame> {
        let api = api()?;
        // SAFETY: imagen válida; el bloqueo de bits se libera antes de salir; la copia no pasa
        // del tamaño de las filas bloqueadas.
        let (w, h, pixels) = unsafe {
            let (mut w, mut h) = (0u32, 0u32);
            (api.width)(self.ptr, &mut w);
            (api.height)(self.ptr, &mut h);
            if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 100_000_000 {
                return None;
            }
            let rect = Rect {
                x: 0,
                y: 0,
                w: w as i32,
                h: h as i32,
            };
            let mut data: BitmapData = std::mem::zeroed();
            if (api.lock)(
                self.ptr,
                &rect,
                IMAGE_LOCK_MODE_READ,
                PIXEL_FORMAT_32BPP_PARGB,
                &mut data,
            ) != OK
            {
                return None;
            }
            let row = w as usize * 4;
            let mut pixels = vec![0u8; row * h as usize];
            for y in 0..h as usize {
                let src = (data.scan0 as *const u8).offset(y as isize * data.stride as isize);
                std::ptr::copy_nonoverlapping(src, pixels[y * row..].as_mut_ptr(), row);
            }
            (api.unlock)(self.ptr, &mut data);
            (w, h, pixels)
        };
        let (tw, th) = fit(w, h, max_side);
        let mut frame = Frame::new(tw as i32, th as i32)?;
        if (tw, th) == (w, h) {
            frame.pixels_mut().copy_from_slice(&pixels);
        } else {
            downscale(&pixels, w, h, frame.pixels_mut(), tw, th);
        }
        Some(frame)
    }
}

fn same_guid(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

/// Tamaño que cabe en `max_side` conservando la proporción.
fn fit(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    if w.max(h) <= max_side {
        return (w, h);
    }
    let k = f64::from(max_side) / f64::from(w.max(h));
    (
        ((f64::from(w) * k).round() as u32).max(1),
        ((f64::from(h) * k).round() as u32).max(1),
    )
}

/// Reducción por promedio de áreas (cada píxel de destino promedia los de origen que cubre).
fn downscale(src: &[u8], w: u32, h: u32, dst: &mut [u8], tw: u32, th: u32) {
    let (w, h, tw, th) = (w as usize, h as usize, tw as usize, th as usize);
    for ty in 0..th {
        let (y0, y1) = (ty * h / th, ((ty + 1) * h / th).max(ty * h / th + 1).min(h));
        for tx in 0..tw {
            let (x0, x1) = (tx * w / tw, ((tx + 1) * w / tw).max(tx * w / tw + 1).min(w));
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = &src[(y * w + x) * 4..(y * w + x) * 4 + 4];
                    for c in 0..4 {
                        sum[c] += u32::from(p[c]);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (ty * tw + tx) * 4;
            for c in 0..4 {
                dst[o + c] = (sum[c] / n) as u8;
            }
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        if let Some(api) = api() {
            // SAFETY: imagen propia, liberada una sola vez (antes que su flujo).
            unsafe { (api.dispose)(self.ptr) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_images_shrink_without_distortion() {
        assert_eq!(fit(100, 50, 1920), (100, 50));
        assert_eq!(fit(3840, 2160, 1920), (1920, 1080));
        assert_eq!(fit(10, 4000, 1000), (3, 1000));
    }

    #[test]
    fn downscale_averages_areas() {
        // 2×2 → 1×1: el promedio de los cuatro píxeles.
        let src = [
            0, 0, 0, 255, 100, 100, 100, 255, 200, 200, 200, 255, 100, 100, 100, 255,
        ];
        let mut dst = [0u8; 4];
        downscale(&src, 2, 2, &mut dst, 1, 1);
        assert_eq!(dst, [100, 100, 100, 255]);
    }
}
