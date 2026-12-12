//! Vídeo MP4 con Media Foundation (*Source Reader*), cargado bajo demanda.
//!
//! Un hilo propio decodifica el vídeo a su velocidad real (en bucle) y deja el último fotograma
//! en memoria compartida; la interfaz solo lo copia cuando cambia. Así decodificar nunca retrasa
//! el dibujo ni la captura. El audio se ignora.
//!
//! `windows-sys` no incluye las interfaces COM de Media Foundation: se llaman por su tabla de
//! métodos (índices de `mfidl.h`/`mfreadwrite.h`), en este único archivo.

// Las funciones se obtienen con `GetProcAddress`; el tipo de cada campo da la firma.
#![allow(clippy::missing_transmute_annotations)]

use super::{proc, wide_path, Frame};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::core::GUID;

const MF_VERSION: u32 = 0x0002_0070;
const MFSTARTUP_LITE: u32 = 1;
const FIRST_VIDEO_STREAM: u32 = 0xFFFF_FFFC;
pub(super) const ALL_STREAMS: u32 = 0xFFFF_FFFE;
pub(super) const READERF_ENDOFSTREAM: u32 = 0x2;
pub(super) const READERF_ERROR: u32 = 0x1;
/// Lado máximo del vídeo decodificado (se reduce con el procesador de vídeo si es mayor).
const MAX_VIDEO_SIDE: u32 = 1280;

pub(super) const MF_MT_MAJOR_TYPE: GUID = GUID::from_u128(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
pub(super) const MF_MT_SUBTYPE: GUID = GUID::from_u128(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
const MF_MT_FRAME_SIZE: GUID = GUID::from_u128(0x1652c33d_d6b2_4012_b834_72030849a37d);
const MF_MT_FRAME_RATE: GUID = GUID::from_u128(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
const MF_MT_DEFAULT_STRIDE: GUID = GUID::from_u128(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
const MEDIA_TYPE_VIDEO: GUID = GUID::from_u128(0x73646976_0000_0010_8000_00aa00389b71);
const VIDEO_FORMAT_RGB32: GUID = GUID::from_u128(0x00000016_0000_0010_8000_00aa00389b71);
const ADVANCED_VIDEO_PROCESSING: GUID = GUID::from_u128(0x0f81da2c_b537_4672_a8b2_a681b17307a3);
const GUID_NULL: GUID = GUID::from_u128(0);

type CreateAttributes = unsafe extern "system" fn(*mut *mut c_void, u32) -> i32;
type CreateMediaType = unsafe extern "system" fn(*mut *mut c_void) -> i32;
type CreateReader = unsafe extern "system" fn(*const u16, *mut c_void, *mut *mut c_void) -> i32;
type Startup = unsafe extern "system" fn(u32, u32) -> i32;
pub(super) type CoInit = unsafe extern "system" fn(*mut c_void, u32) -> i32;

pub(super) struct Api {
    pub(super) create_attributes: CreateAttributes,
    pub(super) create_media_type: CreateMediaType,
    pub(super) create_reader: CreateReader,
}

pub(super) fn api() -> Option<Api> {
    // SAFETY: firmas de mfapi.h/mfreadwrite.h; las DLL no se descargan.
    unsafe {
        let startup: Startup = std::mem::transmute(proc("mfplat.dll", "MFStartup")?);
        if startup(MF_VERSION, MFSTARTUP_LITE) < 0 {
            return None;
        }
        Some(Api {
            create_attributes: std::mem::transmute(proc("mfplat.dll", "MFCreateAttributes")?),
            create_media_type: std::mem::transmute(proc("mfplat.dll", "MFCreateMediaType")?),
            create_reader: std::mem::transmute(proc(
                "mfreadwrite.dll",
                "MFCreateSourceReaderFromURL",
            )?),
        })
    }
}

/// Puntero COM propio (se libera con `Release`).
pub(super) struct Com(pub(super) *mut c_void);

impl Com {
    /// Método `index` de la tabla del objeto.
    pub(super) unsafe fn method(&self, index: usize) -> usize {
        let vtbl = *(self.0 as *const *const usize);
        *vtbl.add(index)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `Release` (IUnknown, índice 2) de un puntero propio.
            unsafe {
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(self.method(2));
                release(self.0);
            }
        }
    }
}

// Índices de los métodos usados (IUnknown = 0–2; IMFAttributes = 3–32).
pub(super) const ATTR_GET_UINT32: usize = 7;
pub(super) const ATTR_GET_UINT64: usize = 8;
pub(super) const ATTR_SET_UINT32: usize = 21;
pub(super) const ATTR_SET_UINT64: usize = 22;
pub(super) const ATTR_SET_GUID: usize = 24;
pub(super) const SAMPLE_CONVERT_TO_CONTIGUOUS: usize = 41;
pub(super) const BUFFER_LOCK: usize = 3;
pub(super) const BUFFER_UNLOCK: usize = 4;
pub(super) const READER_SET_STREAM_SELECTION: usize = 4;
pub(super) const READER_GET_CURRENT_TYPE: usize = 6;
pub(super) const READER_SET_CURRENT_TYPE: usize = 7;
pub(super) const READER_SET_POSITION: usize = 8;
pub(super) const READER_READ_SAMPLE: usize = 9;

pub(super) unsafe fn set_guid(obj: &Com, key: &GUID, value: &GUID) -> i32 {
    let f: unsafe extern "system" fn(*mut c_void, *const GUID, *const GUID) -> i32 =
        std::mem::transmute(obj.method(ATTR_SET_GUID));
    f(obj.0, key, value)
}

pub(super) unsafe fn set_u32(obj: &Com, key: &GUID, value: u32) -> i32 {
    let f: unsafe extern "system" fn(*mut c_void, *const GUID, u32) -> i32 =
        std::mem::transmute(obj.method(ATTR_SET_UINT32));
    f(obj.0, key, value)
}

pub(super) unsafe fn set_u64(obj: &Com, key: &GUID, value: u64) -> i32 {
    let f: unsafe extern "system" fn(*mut c_void, *const GUID, u64) -> i32 =
        std::mem::transmute(obj.method(ATTR_SET_UINT64));
    f(obj.0, key, value)
}

pub(super) unsafe fn get_u64(obj: &Com, key: &GUID) -> Option<u64> {
    let f: unsafe extern "system" fn(*mut c_void, *const GUID, *mut u64) -> i32 =
        std::mem::transmute(obj.method(ATTR_GET_UINT64));
    let mut v = 0;
    (f(obj.0, key, &mut v) >= 0).then_some(v)
}

pub(super) unsafe fn get_u32(obj: &Com, key: &GUID) -> Option<u32> {
    let f: unsafe extern "system" fn(*mut c_void, *const GUID, *mut u32) -> i32 =
        std::mem::transmute(obj.method(ATTR_GET_UINT32));
    let mut v = 0;
    (f(obj.0, key, &mut v) >= 0).then_some(v)
}

/// Último fotograma decodificado (BGRA opaco, filas de arriba abajo).
struct Latest {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
    seq: u64,
}

struct Reader {
    reader: Com,
    width: i32,
    height: i32,
    stride: i32,
    frame_time: Duration,
}

impl Reader {
    unsafe fn open(path: &Path) -> Result<Reader, String> {
        let api = api().ok_or("Media Foundation unavailable")?;
        let mut attrs = null_mut();
        if (api.create_attributes)(&mut attrs, 1) < 0 {
            return Err("MFCreateAttributes".into());
        }
        let attrs = Com(attrs);
        set_u32(&attrs, &ADVANCED_VIDEO_PROCESSING, 1);
        let url = wide_path(path);
        let mut reader = null_mut();
        let hr = (api.create_reader)(url.as_ptr(), attrs.0, &mut reader);
        if hr < 0 || reader.is_null() {
            return Err(format!("cannot open video (0x{:08X})", hr as u32));
        }
        let reader = Com(reader);
        let select: unsafe extern "system" fn(*mut c_void, u32, i32) -> i32 =
            std::mem::transmute(reader.method(READER_SET_STREAM_SELECTION));
        select(reader.0, ALL_STREAMS, 0);
        if select(reader.0, FIRST_VIDEO_STREAM, 1) < 0 {
            return Err("no video stream".into());
        }
        let get_type: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(reader.method(READER_GET_CURRENT_TYPE));
        let set_type: unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut c_void) -> i32 =
            std::mem::transmute(reader.method(READER_SET_CURRENT_TYPE));
        // Tamaño original, para reducirlo si es muy grande.
        let mut native = null_mut();
        let native_size = if get_type(reader.0, FIRST_VIDEO_STREAM, &mut native) >= 0 {
            let t = Com(native);
            get_u64(&t, &MF_MT_FRAME_SIZE)
        } else {
            None
        };
        let request = |size: Option<u64>| -> i32 {
            let mut mt = null_mut();
            if (api.create_media_type)(&mut mt) < 0 {
                return -1;
            }
            let mt = Com(mt);
            set_guid(&mt, &MF_MT_MAJOR_TYPE, &MEDIA_TYPE_VIDEO);
            set_guid(&mt, &MF_MT_SUBTYPE, &VIDEO_FORMAT_RGB32);
            if let Some(s) = size {
                set_u64(&mt, &MF_MT_FRAME_SIZE, s);
            }
            set_type(reader.0, FIRST_VIDEO_STREAM, null_mut(), mt.0)
        };
        let scaled = native_size.and_then(|s| {
            let (w, h) = ((s >> 32) as u32, s as u32);
            if w.max(h) <= MAX_VIDEO_SIDE || w == 0 || h == 0 {
                return None;
            }
            let k = f64::from(MAX_VIDEO_SIDE) / f64::from(w.max(h));
            let (tw, th) = (
                ((f64::from(w) * k) as u32 & !1).max(2),
                ((f64::from(h) * k) as u32 & !1).max(2),
            );
            Some((u64::from(tw) << 32) | u64::from(th))
        });
        if scaled.map_or(true, |s| request(Some(s)) < 0) && request(None) < 0 {
            return Err("cannot convert video to RGB".into());
        }
        let mut current = null_mut();
        if get_type(reader.0, FIRST_VIDEO_STREAM, &mut current) < 0 {
            return Err("media type".into());
        }
        let current = Com(current);
        let size = get_u64(&current, &MF_MT_FRAME_SIZE).ok_or("frame size")?;
        let (width, height) = ((size >> 32) as i32, (size & 0xFFFF_FFFF) as i32);
        if width <= 0 || height <= 0 {
            return Err("frame size".into());
        }
        let stride = get_u32(&current, &MF_MT_DEFAULT_STRIDE)
            .map(|s| s as i32)
            .unwrap_or(width * 4);
        let frame_time = get_u64(&current, &MF_MT_FRAME_RATE)
            .map(|r| ((r >> 32) as u32, r as u32))
            .filter(|&(n, d)| n > 0 && d > 0)
            .map(|(n, d)| Duration::from_secs_f64(f64::from(d) / f64::from(n)))
            .unwrap_or(Duration::from_millis(16))
            .clamp(Duration::from_millis(4), Duration::from_millis(1000));
        Ok(Reader {
            reader,
            width,
            height,
            stride,
            frame_time,
        })
    }

    /// Siguiente fotograma (al llegar al final vuelve al principio). `None` si falla.
    unsafe fn read(&self, out: &mut Vec<u8>) -> Option<()> {
        let read: unsafe extern "system" fn(
            *mut c_void,
            u32,
            u32,
            *mut u32,
            *mut u32,
            *mut i64,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(self.reader.method(READER_READ_SAMPLE));
        for _ in 0..3 {
            let (mut index, mut flags, mut time) = (0u32, 0u32, 0i64);
            let mut sample = null_mut();
            if read(
                self.reader.0,
                FIRST_VIDEO_STREAM,
                0,
                &mut index,
                &mut flags,
                &mut time,
                &mut sample,
            ) < 0
                || flags & READERF_ERROR != 0
            {
                return None;
            }
            let sample = Com(sample);
            if flags & READERF_ENDOFSTREAM != 0 {
                self.rewind();
                continue;
            }
            if sample.0.is_null() {
                continue; // p. ej. cambio de formato: se pide otro
            }
            let convert: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
                std::mem::transmute(sample.method(SAMPLE_CONVERT_TO_CONTIGUOUS));
            let mut buffer = null_mut();
            if convert(sample.0, &mut buffer) < 0 {
                return None;
            }
            let buffer = Com(buffer);
            let lock: unsafe extern "system" fn(
                *mut c_void,
                *mut *mut u8,
                *mut u32,
                *mut u32,
            ) -> i32 = std::mem::transmute(buffer.method(BUFFER_LOCK));
            let unlock: unsafe extern "system" fn(*mut c_void) -> i32 =
                std::mem::transmute(buffer.method(BUFFER_UNLOCK));
            let (mut data, mut max, mut len) = (null_mut(), 0u32, 0u32);
            if lock(buffer.0, &mut data, &mut max, &mut len) < 0 {
                return None;
            }
            let row = self.width as usize * 4;
            let stride = self.stride.unsigned_abs() as usize;
            let needed = stride * (self.height as usize - 1) + row;
            if (len as usize) >= needed && stride >= row {
                out.resize(row * self.height as usize, 0);
                for y in 0..self.height as usize {
                    // Paso negativo: la imagen viene de abajo arriba.
                    let src_row = if self.stride < 0 {
                        self.height as usize - 1 - y
                    } else {
                        y
                    };
                    let src = data.add(src_row * stride);
                    let dst = &mut out[y * row..(y + 1) * row];
                    std::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), row);
                    for px in dst.chunks_exact_mut(4) {
                        px[3] = 255; // RGB32: el cuarto byte no es alfa
                    }
                }
            }
            unlock(buffer.0);
            return Some(());
        }
        None
    }

    unsafe fn rewind(&self) {
        let set: unsafe extern "system" fn(*mut c_void, *const GUID, *const [u64; 3]) -> i32 =
            std::mem::transmute(self.reader.method(READER_SET_POSITION));
        // PROPVARIANT con VT_I8 (20) = 0.
        let var: [u64; 3] = [20, 0, 0];
        set(self.reader.0, &GUID_NULL, &var);
    }
}

/// Vídeo en reproducción (en bucle) en un hilo propio.
pub struct Video {
    latest: Arc<Mutex<Latest>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    frame_time: Duration,
    seen: u64,
}

impl Video {
    pub fn open(path: &Path) -> Result<Video, String> {
        let latest = Arc::new(Mutex::new(Latest {
            width: 0,
            height: 0,
            pixels: Vec::new(),
            seq: 0,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel::<Result<Duration, String>>();
        let path = path.to_owned();
        let (l2, s2) = (latest.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("kps-video".into())
            .spawn(move || {
                // SAFETY: COM se inicia en este hilo antes de usar Media Foundation; todos los
                // objetos se crean, usan y liberan aquí.
                unsafe {
                    if let Some(f) = proc("ole32.dll", "CoInitializeEx") {
                        let init: CoInit = std::mem::transmute(f);
                        init(null_mut(), 0); // COINIT_MULTITHREADED
                    }
                    let reader = match Reader::open(&path) {
                        Ok(r) => r,
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            return;
                        }
                    };
                    let mut buf = Vec::new();
                    if reader.read(&mut buf).is_none() {
                        let _ = tx.send(Err("cannot decode video".into()));
                        return;
                    }
                    publish(&l2, reader.width, reader.height, &mut buf);
                    let _ = tx.send(Ok(reader.frame_time));
                    let mut due = Instant::now() + reader.frame_time;
                    while !s2.load(Ordering::Acquire) {
                        let now = Instant::now();
                        if due > now {
                            std::thread::sleep((due - now).min(Duration::from_millis(50)));
                            continue;
                        }
                        if reader.read(&mut buf).is_none() {
                            break;
                        }
                        publish(&l2, reader.width, reader.height, &mut buf);
                        due += reader.frame_time;
                        if due + reader.frame_time * 4 < Instant::now() {
                            due = Instant::now() + reader.frame_time; // no acumular retraso
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let frame_time = match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(t)) => t,
            Ok(Err(e)) => {
                let _ = thread.join();
                return Err(e);
            }
            Err(_) => {
                stop.store(true, Ordering::Release);
                return Err("video timeout".into());
            }
        };
        Ok(Video {
            latest,
            stop,
            thread: Some(thread),
            frame_time,
            seen: 0,
        })
    }

    pub fn frame_duration(&self) -> Duration {
        self.frame_time
    }

    pub fn first_frame(&mut self) -> Option<Frame> {
        let l = self.latest.lock().ok()?;
        let mut f = Frame::new(l.width, l.height)?;
        if l.pixels.len() == f.pixels().len() {
            f.pixels_mut().copy_from_slice(&l.pixels);
        }
        self.seen = l.seq;
        Some(f)
    }

    /// El hilo decodifica a su ritmo: aquí no hace falta saltar nada.
    pub fn skip_frame(&mut self) {}

    /// Copia el último fotograma si es nuevo. Devuelve `true` si cambió.
    pub fn next_frame(&mut self, frame: &mut Frame) -> bool {
        let Ok(l) = self.latest.lock() else {
            return false;
        };
        if l.seq == self.seen {
            return false;
        }
        self.seen = l.seq;
        if frame.width != l.width || frame.height != l.height {
            match Frame::new(l.width, l.height) {
                Some(f) => *frame = f,
                None => return false,
            }
        }
        if l.pixels.len() == frame.pixels().len() {
            frame.pixels_mut().copy_from_slice(&l.pixels);
        }
        true
    }
}

fn publish(latest: &Mutex<Latest>, width: i32, height: i32, buf: &mut Vec<u8>) {
    if let Ok(mut l) = latest.lock() {
        l.width = width;
        l.height = height;
        std::mem::swap(&mut l.pixels, buf);
        l.seq += 1;
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
