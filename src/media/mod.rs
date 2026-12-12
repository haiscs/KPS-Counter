//! Imágenes y vídeos del overlay (fondo e imágenes por celda).
//!
//! - PNG/JPG: un fotograma (con transparencia si la tiene).
//! - GIF: todos sus fotogramas, cada uno con su propia duración (la de el archivo, en centésimas
//!   de segundo; como los navegadores, una duración de 0 o 10 ms se muestra 100 ms).
//! - MP4: vídeo decodificado con Media Foundation (ver [`video`]); usa más CPU/GPU.
//!
//! GDI+ (imágenes) y Media Foundation (vídeo) se cargan **solo cuando se usan**: un perfil sin
//! imágenes no carga ninguna biblioteca más y conserva el consumo de memoria de siempre.
//!
//! Los fotogramas se guardan en una sección DIB de 32 bits con alfa premultiplicado, lista para
//! `AlphaBlend`.

pub mod audio;
mod gdip;
pub mod video;

use std::path::Path;
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    AlphaBlend, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush,
    SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HALFTONE, HBITMAP, HDC, HGDIOBJ,
    SRCCOPY,
};

pub use kps_core::assets::MediaKind;

/// Lado máximo de un fotograma decodificado (las imágenes mayores se reducen al cargarlas: un
/// overlay nunca necesita más y así un GIF grande no ocupa cientos de MB).
pub const MAX_SIDE: u32 = 1920;

/// Mapa de bits BGRA de 32 bits (alfa premultiplicado, filas de arriba abajo) con su DC.
pub struct Frame {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
    /// Tiene píxeles no opacos (se dibuja con `AlphaBlend`; si no, con `StretchBlt`).
    pub alpha: bool,
}

impl Frame {
    pub fn new(width: i32, height: i32) -> Option<Frame> {
        let (width, height) = (width.max(1), height.max(1));
        // SAFETY: estructuras locales inicializadas; el mapa de bits y el DC pasan a ser
        // propiedad de Frame (se liberan en Drop).
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // de arriba abajo
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits: *mut core::ffi::c_void = null_mut();
            let bitmap =
                CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                DeleteObject(bitmap);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            Some(Frame {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
                alpha: false,
            })
        }
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    /// Píxeles BGRA (premultiplicados), `width * height * 4` bytes.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        // SAFETY: la sección DIB tiene exactamente ese tamaño y vive tanto como `self`; GDI no
        // la está usando (se vacía su cola antes de devolverla).
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize)
        }
    }

    pub fn pixels(&self) -> &[u8] {
        // SAFETY: igual que `pixels_mut`, solo lectura.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize)
        }
    }

    /// Recalcula `alpha` a partir de los píxeles.
    pub fn detect_alpha(&mut self) {
        self.alpha = self.pixels().chunks_exact(4).any(|p| p[3] != 255);
    }

    /// Dibuja el fotograma cubriendo `dest` sin deformarlo (se recorta lo que sobra, centrado).
    pub fn draw_cover(&self, dst: HDC, dest: RECT) {
        let (dw, dh) = (dest.right - dest.left, dest.bottom - dest.top);
        if dw <= 0 || dh <= 0 {
            return;
        }
        let (sw, sh) = (self.width as f64, self.height as f64);
        let scale = (dw as f64 / sw).max(dh as f64 / sh);
        let (cw, ch) = (
            (dw as f64 / scale).round().clamp(1.0, sw) as i32,
            (dh as f64 / scale).round().clamp(1.0, sh) as i32,
        );
        let (cx, cy) = ((self.width - cw) / 2, (self.height - ch) / 2);
        // SAFETY: DC válidos; los rectángulos de origen están dentro del fotograma.
        unsafe {
            if self.alpha {
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                AlphaBlend(
                    dst, dest.left, dest.top, dw, dh, self.dc, cx, cy, cw, ch, blend,
                );
            } else {
                SetStretchBltMode(dst, HALFTONE);
                SetBrushOrgEx(dst, 0, 0, null_mut());
                StretchBlt(
                    dst, dest.left, dest.top, dw, dh, self.dc, cx, cy, cw, ch, SRCCOPY,
                );
            }
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: objetos propios, liberados una sola vez tras restaurar el mapa de bits original.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// Mezcla un color sólido sobre `rect` con opacidad `alpha` (0–255).
pub fn tint(dst: HDC, rect: RECT, rgb: u32, alpha: u8) {
    let Some(mut px) = Frame::new(1, 1) else {
        return;
    };
    let (r, g, b) = ((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    px.pixels_mut().copy_from_slice(&[b, g, r, 255]);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: 0,
    };
    // SAFETY: DC válidos; origen de 1×1 estirado al rectángulo.
    unsafe {
        AlphaBlend(
            dst,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            px.dc,
            0,
            0,
            1,
            1,
            blend,
        );
    }
}

enum Source {
    Still,
    Gif {
        image: gdip::Image,
        delays: Vec<Duration>,
        index: usize,
    },
    Video(video::Video),
}

/// Imagen o vídeo cargado, con el fotograma actual listo para dibujar.
pub struct Media {
    frame: Frame,
    source: Source,
    /// Cuándo hay que pasar al fotograma siguiente (`None`: imagen fija).
    next_at: Option<Instant>,
}

impl Media {
    pub fn open(path: &Path) -> Result<Media, String> {
        let kind = kind_of(path).ok_or_else(|| "unsupported file type".to_owned())?;
        let now = Instant::now();
        match kind {
            MediaKind::Image | MediaKind::Gif => {
                let image = gdip::Image::open(path)?;
                let frames = image.frame_count();
                let mut frame = image.render(MAX_SIDE).ok_or("decode")?;
                frame.detect_alpha();
                if frames > 1 {
                    let delays = image.delays(frames);
                    let first = delays.first().copied().unwrap_or(DEFAULT_DELAY);
                    Ok(Media {
                        frame,
                        source: Source::Gif {
                            image,
                            delays,
                            index: 0,
                        },
                        next_at: Some(now + first),
                    })
                } else {
                    Ok(Media {
                        frame,
                        source: Source::Still,
                        next_at: None,
                    })
                }
            }
            MediaKind::Video => {
                let mut v = video::Video::open(path)?;
                let frame = v.first_frame().ok_or("decode")?;
                let next = v.frame_duration();
                Ok(Media {
                    frame,
                    source: Source::Video(v),
                    next_at: Some(now + next),
                })
            }
        }
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Siguiente cambio de fotograma (`None`: imagen fija).
    pub fn next_due(&self) -> Option<Instant> {
        self.next_at
    }

    /// Avanza los fotogramas que tocan a `now`. Devuelve `true` si cambió la imagen.
    pub fn advance(&mut self, now: Instant) -> bool {
        let Some(mut due) = self.next_at else {
            return false;
        };
        if now < due {
            return false;
        }
        match &mut self.source {
            Source::Still => false,
            Source::Gif {
                image,
                delays,
                index,
            } => {
                // Respeta la duración de cada fotograma; si se acumuló retraso (ventana oculta),
                // salta fotogramas en lugar de acelerar la animación.
                let mut steps = 0;
                while due <= now && steps < delays.len() * 2 {
                    *index = (*index + 1) % delays.len();
                    due += delays[*index];
                    steps += 1;
                }
                if due <= now {
                    due = now + delays[*index];
                }
                self.next_at = Some(due);
                if image.select(*index) {
                    if let Some(mut f) = image.render(MAX_SIDE) {
                        f.detect_alpha();
                        self.frame = f;
                    }
                }
                true
            }
            Source::Video(v) => {
                let step = v.frame_duration();
                let mut skipped = 0;
                while due + step <= now && skipped < 30 {
                    due += step;
                    skipped += 1;
                    v.skip_frame();
                }
                let changed = v.next_frame(&mut self.frame);
                self.next_at = Some((due + step).max(now + Duration::from_millis(1)));
                changed
            }
        }
    }
}

/// Duración de un fotograma GIF sin duración válida (como los navegadores).
pub const DEFAULT_DELAY: Duration = Duration::from_millis(100);

pub fn kind_of(path: &Path) -> Option<MediaKind> {
    kps_core::assets::kind_of(path)
}

/// Ruta como texto ancho terminado en NUL.
pub(crate) fn wide_path(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Carga una función de una DLL del sistema bajo demanda.
pub(crate) fn proc(dll: &str, name: &str) -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    let wdll = crate::win::wide(dll);
    let cname: Vec<u8> = name.bytes().chain([0]).collect();
    // SAFETY: nombres terminados en NUL; la DLL se busca solo en System32 y no se descarga
    // nunca (las funciones obtenidas siguen siendo válidas).
    unsafe {
        let module = LoadLibraryExW(wdll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return None;
        }
        GetProcAddress(module, cname.as_ptr()).map(|f| f as usize)
    }
}
