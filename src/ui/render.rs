//! Dibujo de la ventana con GDI.
//!
//! Rasterizar texto con GDI (`DrawTextW`) es caro, sobre todo con fuentes grandes cuyos glifos
//! no entran en la caché de GDI: medido, ~0,5 ms por fotograma. Por eso nada de texto se dibuja
//! en cada fotograma:
//! - **Capa estática**: fondo, teclas, nombres de tecla y barra de estado se dibujan una sola vez
//!   en dos variantes (teclas sueltas / pulsadas).
//! - **Tiras de dígitos**: los dígitos 0–9 de cada combinación fuente/color se dibujan una vez; un
//!   número se compone con un `BitBlt` por dígito. Como cada tira se dibuja sobre el mismo color
//!   de fondo sólido que tendrá en pantalla, el resultado es idéntico al texto dibujado directamente.
//!
//! Todo se regenera solo al cambiar el tamaño, los colores, las teclas o el estado. Un fotograma
//! normal es una docena de copias de mapas de bits, sin asignaciones de memoria.

use crate::config::Config;
use crate::engine::Snapshot;
use crate::i18n::{tr, T};
use crate::layout;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::mem::zeroed;
use windows_sys::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, DeleteDC,
    DeleteObject, DrawTextW, Ellipse, FillRect, GetStockObject, GetTextExtentPoint32W,
    GetTextMetricsW, LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetDCBrushColor,
    SetTextColor, TextOutW, ANTIALIASED_QUALITY, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DC_BRUSH,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_BOTTOM, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_TOP, DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL, FW_SEMIBOLD,
    HBITMAP, HBRUSH, HDC, HFONT, HGDIOBJ, HPEN, NULL_BRUSH, NULL_PEN, OUT_DEFAULT_PRECIS, PS_DOT,
    PS_SOLID, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};

/// Color clave de transparencia: los píxeles de este color no se muestran (fondo transparente).
/// Es un color casi negro improbable en los temas, de modo que el borde suavizado del texto se
/// funde con un tono oscuro y se percibe como una sombra.
pub const COLOR_KEY: COLORREF = 0x0003_0201;

pub enum Status<'a> {
    Active,
    Inactive,
    Binding(&'a [u16]),
}

pub struct View<'a> {
    pub snapshot: &'a Snapshot,
    pub labels: &'a [Vec<u16>],
    pub held: u32,
    pub config: &'a Config,
    /// Entradas y líneas de la pestaña visible (el resto de pestañas no se dibuja).
    pub keys: &'a [crate::keys::KeyId],
    pub lines: &'a [usize],
    /// Columna de cada entrada (con huecos; ver [layout::cells]).
    pub cols: &'a [usize],
    /// Tamaño de cada entrada (en cuartos; ver [layout::Span]).
    pub spans: &'a [layout::Span],
    /// Nombres de las pestañas (la barra de pestañas solo se muestra si hay dos o más) y la
    /// pestaña activa.
    pub tabs: &'a [Vec<u16>],
    pub active_tab: usize,
    pub status: Status<'a>,
    pub hint: &'a [u16],
    /// Rótulos de la columna derecha de la cabecera: máximo y total.
    pub header_words: [&'a str; 2],
    /// Modo «Organizar entradas» (arrastrar y soltar).
    pub edit: bool,
    /// Arrastre en curso (se dibuja encima de cada fotograma; no forma parte de la caché).
    pub drag: Option<DragView<'a>>,
    /// KPS por dispositivo (teclado, ratón) cuando el preset monitoriza ambos.
    pub device_kps: Option<(u32, u32)>,
    /// KPS con decimales ya formateado («15.30»); `None` = conteo entero (comportamiento actual).
    pub kps_text: Option<&'a str>,
    pub tab_drag: Option<TabDragView>,
    /// Funciones 2.0.0 (todo desactivado con `Extras::default()`).
    pub extras: Extras<'a>,
}

/// Funciones 2.0.0 que se dibujan sobre el overlay. Con el valor predeterminado no se dibuja nada
/// más y el coste por fotograma es el de siempre.
#[derive(Default)]
pub struct Extras<'a> {
    /// Duración de la última pulsación de cada entrada visible (ms).
    pub holds: Option<&'a [Option<u64>]>,
    /// KPS total de los últimos segundos, del más antiguo al más reciente.
    pub graph: Option<&'a [f32]>,
    /// Texto del balance entre manos («L 52% · R 48%»).
    pub hands: Option<&'a [u16]>,
    /// Líneas del panel de la prueba de tapping (la primera, más grande).
    pub tap: Option<&'a [Vec<u16>]>,
    /// Intensidad del destello de récord (0 = nada, 1 = máximo).
    pub flash: f32,
    /// Color (0xRRGGBB) del número de cada entrada visible (mapa de calor por tecla).
    pub heat_keys: Option<&'a [u32]>,
    /// Color de la cifra grande (mapa de calor universal).
    pub heat_big: Option<u32>,
    /// Imagen o fotograma de vídeo de fondo.
    pub background: Option<&'a crate::media::Frame>,
    /// Imagen de cada entrada visible (`None` = sin imagen).
    pub cells: &'a [Option<&'a crate::media::Frame>],
}

impl Extras<'_> {
    /// Celdas con imagen (bit `i` = entrada `i`).
    fn cell_mask(&self) -> u32 {
        self.cells
            .iter()
            .take(32)
            .enumerate()
            .filter(|(_, c)| c.is_some())
            .fold(0, |m, (i, _)| m | (1 << i))
    }

    /// Hay imágenes: el fondo de las capas se dibuja con el color clave y se compone encima.
    fn keyed(&self) -> bool {
        self.background.is_some() || self.cell_mask() != 0
    }
}

/// Estado visual de un arrastre.
pub struct DragView<'a> {
    /// Entrada arrastrada (índice en la lista plana): su celda se muestra vacía.
    pub from: usize,
    /// Copia flotante de la entrada, bajo el cursor.
    pub ghost: RECT,
    /// Marca del destino (ninguna si soltar no cambiaría nada): una barra (línea o columna
    /// nueva) o, con `indicator_frame`, el contorno de la celda de destino.
    pub indicator: Option<RECT>,
    pub indicator_frame: bool,
    pub label: &'a [u16],
    /// Al estirar, el tamaño nuevo (sustituye al nombre): si la entrada crece más allá del borde
    /// no se vería de otro modo, porque la ventana no cambia hasta soltar.
    pub size: Vec<u16>,
    /// `false` si el cursor está fuera de la zona de entradas (soltar cancela).
    pub valid: bool,
    /// Pestaña sobre la que se soltaría la entrada (se resalta): mover a otra pestaña.
    pub tab_target: Option<RECT>,
    /// Entradas que cambiarían de sitio al soltar.
    pub moved: Vec<Moved>,
}

/// Una entrada que se aparta (o se intercambia) durante un arrastre o un estirado.
pub struct Moved {
    /// Índice en la lista plana.
    pub index: usize,
    /// Su sitio nuevo o, sin `frame`, una barra en el borde por el que quedaría fuera.
    pub to: RECT,
    pub frame: bool,
}

/// Estado visual del arrastre de una pestaña (reordenar).
pub struct TabDragView {
    /// Pestaña arrastrada (se atenúa).
    pub from: usize,
    /// Barra vertical donde quedaría al soltar (ninguna si no cambiaría nada).
    pub indicator: Option<RECT>,
}

/// 0xRRGGBB → COLORREF (0x00BBGGRR).
pub fn colorref(rgb: u32) -> COLORREF {
    ((rgb >> 16) & 0xFF) | (rgb & 0xFF00) | ((rgb & 0xFF) << 16)
}

/// COLORREF → 0xRRGGBB.
pub fn rgb_from_colorref(c: COLORREF) -> u32 {
    colorref(c)
}

fn blend(a: u32, b: u32, t: f32) -> COLORREF {
    let ch = |shift: u32| {
        let x = ((a >> shift) & 0xFF) as f32;
        let y = ((b >> shift) & 0xFF) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    colorref(ch(16) | ch(8) | ch(0))
}

/// Texto legible (oscuro o claro) sobre un fondo dado.
fn on_color(rgb: u32) -> COLORREF {
    let r = ((rgb >> 16) & 0xFF) as f32;
    let g = ((rgb >> 8) & 0xFF) as f32;
    let b = (rgb & 0xFF) as f32;
    if 0.299 * r + 0.587 * g + 0.114 * b > 150.0 {
        0x0014_1414
    } else {
        0x00FF_FFFF
    }
}

// ---------------------------------------------------------------------------------------------
// Disposición
// ---------------------------------------------------------------------------------------------

struct Layout {
    header: RECT,
    keys: RECT,
    status: Option<RECT>,
    /// Cabeceras de las pestañas (vacío con una sola pestaña).
    tabs: Vec<RECT>,
    tab_text: f32,
    gap: i32,
    /// Celda de cada entrada, en el orden de la lista plana (ver [`layout::cells`]).
    cells: Vec<RECT>,
    big: f32,
    label: f32,
    name: f32,
    value: f32,
    small: f32,
    status_text: f32,
}

pub fn to_rect(r: layout::Rect) -> RECT {
    RECT {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

pub fn from_rect(r: RECT) -> layout::Rect {
    layout::Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Zona de las entradas y separación entre ellas, para un tamaño de ventana dado. La interfaz la
/// usa para calcular destinos de arrastre con exactamente la misma geometría que se dibuja.
pub fn keys_area(width: i32, height: i32, compact: bool, tab_count: usize) -> (layout::Rect, i32) {
    let f = frame(width, height, compact, tab_count);
    (from_rect(f.keys), f.gap)
}

/// Cabeceras de las pestañas (vacío si hay menos de dos), para detectar clics y arrastres con la
/// misma geometría que se dibuja.
pub fn tab_rects(width: i32, height: i32, compact: bool, tab_count: usize) -> Vec<layout::Rect> {
    frame(width, height, compact, tab_count)
        .tabs
        .into_iter()
        .map(from_rect)
        .collect()
}

struct Frame {
    keys: RECT,
    gap: i32,
    header: RECT,
    status: Option<RECT>,
    status_h: i32,
    tabs: Vec<RECT>,
    tab_h: i32,
}

/// Zonas de la ventana. Con dos o más pestañas, una banda superior con sus cabeceras (sin botones
/// de cerrar ni de tamaño: se administran desde el menú) y debajo el panel de la pestaña activa.
fn frame(width: i32, height: i32, compact: bool, tab_count: usize) -> Frame {
    let (w, h) = (width.max(1), height.max(1));
    let pad = (w.min(h) as f32 * 0.05).clamp(3.0, 16.0) as i32;
    let status_h = if compact {
        0
    } else {
        (h as f32 * 0.12).clamp(14.0, 30.0) as i32
    };
    let tab_h = if tab_count >= 2 {
        (h as f32 * 0.11).clamp(16.0, 28.0) as i32
    } else {
        0
    };
    let mut tabs = Vec::new();
    if tab_count >= 2 {
        let strip_w = (w - 2 * pad).max(1);
        let gap = 2;
        let each = ((strip_w - gap * (tab_count as i32 - 1)) / tab_count as i32)
            .min(tab_h * 8)
            .max(1);
        for i in 0..tab_count as i32 {
            let left = pad + i * (each + gap);
            tabs.push(RECT {
                left,
                top: pad / 2,
                right: left + each,
                bottom: pad / 2 + tab_h,
            });
        }
    }
    let top = if tab_count >= 2 {
        pad / 2 + tab_h + pad / 2
    } else {
        pad
    };
    let inner_bottom = h - pad - status_h;
    let inner_h = (inner_bottom - top).max(1);
    // La cabecera no pasa del 25 % del ancho: en ventanas altas (muchas líneas o columnas
    // verticales) el espacio sobrante es para las entradas. Con las proporciones habituales
    // (más ancha que alta) el límite no se alcanza y el aspecto es el de versiones anteriores.
    let header_h = ((inner_h as f32 * if compact { 0.48 } else { 0.42 }) as i32)
        .min((w as f32 * 0.25) as i32)
        .max(1);
    let header = RECT {
        left: pad,
        top,
        right: w - pad,
        bottom: top + header_h,
    };
    let gap = (pad / 2).max(2);
    let keys_rect = RECT {
        left: pad,
        top: header.bottom + gap,
        right: w - pad,
        bottom: inner_bottom.max(header.bottom + gap + 1),
    };
    let status = (!compact).then(|| RECT {
        left: pad,
        top: h - status_h - pad / 2,
        right: w - pad,
        bottom: h - pad / 2,
    });
    Frame {
        keys: keys_rect,
        gap,
        header,
        status,
        status_h,
        tabs,
        tab_h,
    }
}

#[allow(clippy::too_many_arguments)]
fn layout(
    width: i32,
    height: i32,
    compact: bool,
    sizes: &[usize],
    cols: &[usize],
    spans: &[layout::Span],
    vertical: bool,
    tab_count: usize,
) -> Layout {
    let f = frame(width, height, compact, tab_count);
    let (keys_rect, gap, header, status, status_h) =
        (f.keys, f.gap, f.header, f.status, f.status_h);
    let area = from_rect(keys_rect);
    let cells: Vec<RECT> = layout::cells(area, gap, sizes, cols, spans, vertical)
        .into_iter()
        .map(to_rect)
        .collect();
    let w = width.max(1);
    // El texto se dimensiona con una casilla normal, aunque haya entradas estiradas: así todas
    // las letras miden lo mismo.
    let (tile_w, tile_h) = if cells.is_empty() {
        (
            keys_rect.right - keys_rect.left,
            keys_rect.bottom - keys_rect.top,
        )
    } else {
        layout::unit_cell(area, gap, sizes, cols, spans, vertical)
    };
    let (tile_w, tile_h) = (tile_w.max(1) as f32, tile_h.max(1) as f32);
    let header_h = (header.bottom - header.top) as f32;
    Layout {
        header,
        keys: keys_rect,
        status,
        tabs: f.tabs,
        tab_text: f.tab_h as f32 * 0.58,
        gap,
        cells,
        big: header_h * 1.05,
        label: (header_h * 0.30).min(w as f32 * 0.07),
        name: (tile_h * if compact { 0.30 } else { 0.24 }).min(tile_w * 0.28),
        value: (tile_h * if compact { 0.58 } else { 0.44 }).min(tile_w * 0.42),
        small: (tile_h * 0.20).min(tile_w * 0.20),
        status_text: status_h as f32 * 0.62,
    }
}

/// Zonas de una tecla: completa, nombre, valor KPS y total (vacía en modo compacto).
struct Tile {
    rect: RECT,
    name: RECT,
    value: RECT,
    total: RECT,
}

fn tile(lay: &Layout, i: usize, compact: bool) -> Tile {
    tile_in(lay.cells[i], compact)
}

fn tile_in(rect: RECT, compact: bool) -> Tile {
    let tile_h = rect.bottom - rect.top;
    let inset = RECT {
        left: rect.left + 2,
        right: rect.right - 2,
        ..rect
    };
    if compact {
        let split = rect.top + (tile_h as f32 * 0.36) as i32;
        Tile {
            rect,
            name: RECT {
                bottom: split,
                ..inset
            },
            value: RECT {
                top: split,
                ..inset
            },
            total: RECT {
                top: rect.bottom,
                ..inset
            },
        }
    } else {
        let a = rect.top + (tile_h as f32 * 0.30) as i32;
        let b = rect.top + (tile_h as f32 * 0.76) as i32;
        Tile {
            rect,
            name: RECT { bottom: a, ..inset },
            value: RECT {
                top: a,
                bottom: b,
                ..inset
            },
            total: RECT {
                top: b,
                bottom: rect.bottom - 2,
                ..inset
            },
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Superficies y textos pre-renderizados
// ---------------------------------------------------------------------------------------------

/// Mapa de bits en memoria con su DC.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    width: i32,
    height: i32,
}

impl Surface {
    fn new(compatible: HDC, width: i32, height: i32) -> Option<Surface> {
        let (width, height) = (width.max(1), height.max(1));
        // SAFETY: `compatible` es un DC válido; los objetos creados pasan a ser propiedad de
        // Surface, que los libera en Drop.
        unsafe {
            let dc = CreateCompatibleDC(compatible);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(compatible, width, height);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            SetBkMode(dc, TRANSPARENT as i32);
            Some(Surface {
                dc,
                bitmap,
                previous,
                width,
                height,
            })
        }
    }

    fn fill(&self, color: COLORREF) {
        let r = RECT {
            left: 0,
            top: 0,
            right: self.width,
            bottom: self.height,
        };
        // SAFETY: DC propio; DC_BRUSH es un objeto de stock.
        unsafe {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(self.dc, color);
            FillRect(self.dc, &r, brush as HBRUSH);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: objetos propios, liberados una sola vez tras restaurar el mapa de bits original.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
}

/// Copia la región de `src` que empieza en `(sx, sy)` al rectángulo `dest`, recortando a `clip`.
fn blit_clipped(dst: HDC, dest: RECT, src: HDC, (sx, sy): (i32, i32), clip: RECT) {
    let left = dest.left.max(clip.left);
    let top = dest.top.max(clip.top);
    let right = dest.right.min(clip.right);
    let bottom = dest.bottom.min(clip.bottom);
    if right <= left || bottom <= top {
        return;
    }
    let (sx, sy) = (sx + left - dest.left, sy + top - dest.top);
    // SAFETY: DC válidos; el rectángulo de origen está dentro de la superficie de origen.
    unsafe {
        BitBlt(
            dst,
            left,
            top,
            right - left,
            bottom - top,
            src,
            sx,
            sy,
            SRCCOPY,
        )
    };
}

fn rect_at(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

/// Dígitos 0–9 y el punto decimal (glifo 10) dibujados una vez con una fuente y colores dados.
struct Digits {
    surface: Surface,
    x: [i32; 12],
    height: i32,
    /// Distancia de la parte superior de la línea a la línea base.
    ascent: i32,
    /// Espacio interior sobre las mayúsculas y los dígitos (`tmInternalLeading`): el «ojo» de
    /// los dígitos va de `ink_top` a `ascent`.
    ink_top: i32,
}

impl Digits {
    /// Dibuja `n` en `rect` (centrado vertical, como DT_VCENTER). Devuelve el ancho ocupado.
    fn draw(&self, dst: HDC, n: u64, rect: RECT, align: Align) -> i32 {
        let mut buf = [0u8; 20];
        let mut len = 0;
        let mut v = n;
        loop {
            buf[len] = (v % 10) as u8;
            len += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        buf[..len].reverse();
        self.draw_glyphs(dst, &buf[..len], rect, align)
    }

    /// Ancho de los glifos (0–9, 10 = punto).
    fn width_of(&self, glyphs: &[u8]) -> i32 {
        glyphs
            .iter()
            .map(|&d| self.x[d as usize + 1] - self.x[d as usize])
            .sum()
    }

    /// Ancho de un dígito (Segoe UI usa cifras de ancho fijo) y del punto.
    fn digit_w(&self) -> i32 {
        self.x[1] - self.x[0]
    }

    fn dot_w(&self) -> i32 {
        self.x[11] - self.x[10]
    }

    /// Alto visible de los dígitos (sin el espacio interior superior ni el descendente).
    fn ink(&self) -> i32 {
        (self.ascent - self.ink_top).max(1)
    }

    /// Dibuja los glifos (0–9, 10 = punto) en orden.
    fn draw_glyphs(&self, dst: HDC, glyphs: &[u8], rect: RECT, align: Align) -> i32 {
        let width = self.width_of(glyphs);
        let x = match align {
            Align::Left => rect.left,
            Align::Center => rect.left + (rect.right - rect.left - width) / 2,
        };
        let y = rect.top + (rect.bottom - rect.top - self.height) / 2;
        self.draw_at(dst, glyphs, x, y, rect)
    }

    /// Dibuja los glifos con la línea base en `baseline`, empezando en `x` (o terminando en `x`
    /// si `right`), recortados a `clip`. Devuelve el ancho.
    fn draw_on_baseline(
        &self,
        dst: HDC,
        glyphs: &[u8],
        x: i32,
        right: bool,
        baseline: i32,
        clip: RECT,
    ) -> i32 {
        let width = self.width_of(glyphs);
        let x = if right { x - width } else { x };
        self.draw_at(dst, glyphs, x, baseline - self.ascent, clip)
    }

    fn draw_at(&self, dst: HDC, digits: &[u8], mut x: i32, y: i32, rect: RECT) -> i32 {
        let start = x;
        for &d in digits.iter() {
            let (sx, w) = (
                self.x[d as usize],
                self.x[d as usize + 1] - self.x[d as usize],
            );
            blit_clipped(
                dst,
                rect_at(x, y, w, self.height),
                self.surface.dc,
                (sx, 0),
                rect,
            );
            x += w;
        }
        x - start
    }
}

/// Cifras de un número (más significativa primero).
fn digits_of(n: u64) -> Vec<u8> {
    let mut out: Vec<u8> = n.to_string().bytes().map(|b| b - b'0').collect();
    if out.is_empty() {
        out.push(0);
    }
    out
}

/// Separa un KPS con decimales ya formateado («16.913») en parte entera y parte decimal (con el
/// punto: glifo 10).
fn split_decimal(text: &str) -> (Vec<u8>, Vec<u8>) {
    let glyph = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'.' => Some(10),
        _ => None,
    };
    let (int, dec) = text
        .split_once('.')
        .map_or((text, None), |(i, d)| (i, Some(d)));
    let int: Vec<u8> = int.bytes().filter_map(glyph).collect();
    let dec: Vec<u8> = dec
        .map(|d| {
            std::iter::once(10)
                .chain(d.bytes().filter_map(glyph))
                .collect()
        })
        .unwrap_or_default();
    (int, dec)
}

/// Palabra fija pre-renderizada (p. ej. «KPS», «MÁX»).
struct Word {
    surface: Surface,
    ascent: i32,
    ink_top: i32,
}

impl Word {
    /// Alto visible de un texto en mayúsculas (de la parte alta de las mayúsculas a la línea base).
    fn ink(&self) -> i32 {
        (self.ascent - self.ink_top).max(1)
    }

    /// Dibuja la palabra terminando en `right`, con la línea base en `baseline`.
    fn draw_right_on_baseline(&self, dst: HDC, right: i32, baseline: i32, clip: RECT) {
        self.draw_left_on_baseline(dst, right - self.surface.width, baseline, clip);
    }

    /// Dibuja la palabra empezando en `left`, con la línea base en `baseline`.
    fn draw_left_on_baseline(&self, dst: HDC, left: i32, baseline: i32, clip: RECT) {
        let s = &self.surface;
        blit_clipped(
            dst,
            rect_at(left, baseline - self.ascent, s.width, s.height),
            s.dc,
            (0, 0),
            clip,
        );
    }

    fn draw(&self, dst: HDC, rect: RECT, align: Align) {
        let s = &self.surface;
        let x = match align {
            Align::Left => rect.left,
            Align::Center => rect.left + (rect.right - rect.left - s.width) / 2,
        };
        let y = rect.top + (rect.bottom - rect.top - s.height) / 2;
        blit_clipped(dst, rect_at(x, y, s.width, s.height), s.dc, (0, 0), rect);
    }
}

/// Fuentes temporales: solo se usan al regenerar la caché.
struct Fonts {
    name: HFONT,
    value: HFONT,
    small: HFONT,
    status: HFONT,
}

fn make_font(px: f32, weight: u32, smooth: bool, face: &[u16]) -> HFONT {
    let quality = if smooth {
        ANTIALIASED_QUALITY
    } else {
        CLEARTYPE_QUALITY
    };
    // SAFETY: parámetros escalares y nombre de fuente terminado en NUL.
    unsafe {
        CreateFontW(
            -(px.max(6.0) as i32),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            quality as u32,
            (DEFAULT_PITCH as u32) | (FF_DONTCARE as u32),
            face.as_ptr(),
        )
    }
}

impl Fonts {
    fn new(lay: &Layout, smooth: bool, face: &[u16]) -> Fonts {
        let make = |px: f32, weight: u32| make_font(px, weight, smooth, face);
        Fonts {
            name: make(lay.name, FW_SEMIBOLD),
            value: make(lay.value, FW_BOLD),
            small: make(lay.small, FW_NORMAL),
            status: make(lay.status_text, FW_NORMAL),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.name, self.value, self.small, self.status] {
            // SAFETY: fuentes propias; nunca quedan seleccionadas en un DC (se restaura la original).
            unsafe { DeleteObject(font) };
        }
    }
}

/// Mide un texto con una fuente: (ancho, alto de línea).
fn measure(dc: HDC, font: HFONT, text: &[u16]) -> (i32, i32) {
    // SAFETY: DC y fuente válidos; estructuras de salida locales.
    unsafe {
        let old = SelectObject(dc, font);
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        (size.cx, tm.tmHeight)
    }
}

/// (ascendente, espacio interior superior) de una fuente.
fn font_metrics(dc: HDC, font: HFONT) -> (i32, i32) {
    // SAFETY: DC y fuente válidos; estructura de salida local; se restaura la fuente original.
    unsafe {
        let old = SelectObject(dc, font);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        (tm.tmAscent, tm.tmInternalLeading)
    }
}

fn make_digits(compatible: HDC, font: HFONT, fg: COLORREF, bg: COLORREF) -> Option<Digits> {
    // 0–9 y «.» (índice 10, para el KPS con decimales).
    const CHARS: [u16; 11] = [48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 46];
    let mut x = [0i32; 12];
    let mut height = 1;
    for (i, ch) in CHARS.iter().enumerate() {
        let (w, h) = measure(compatible, font, std::slice::from_ref(ch));
        x[i + 1] = x[i] + w.max(1);
        height = h.max(1);
    }
    let surface = Surface::new(compatible, x[11], height)?;
    surface.fill(bg);
    // SAFETY: DC propio de la superficie; se restaura la fuente original.
    unsafe {
        let old = SelectObject(surface.dc, font);
        SetTextColor(surface.dc, fg);
        for (i, ch) in CHARS.iter().enumerate() {
            TextOutW(surface.dc, x[i], 0, ch, 1);
        }
        SelectObject(surface.dc, old);
    }
    let (ascent, ink_top) = font_metrics(compatible, font);
    Some(Digits {
        surface,
        x,
        height,
        ascent,
        ink_top,
    })
}

fn make_word(compatible: HDC, font: HFONT, fg: COLORREF, bg: COLORREF, text: &str) -> Option<Word> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let (w, h) = measure(compatible, font, &wide);
    let surface = Surface::new(compatible, w, h)?;
    surface.fill(bg);
    // SAFETY: DC propio de la superficie; se restaura la fuente original.
    unsafe {
        let old = SelectObject(surface.dc, font);
        SetTextColor(surface.dc, fg);
        TextOutW(surface.dc, 0, 0, wide.as_ptr(), wide.len() as i32);
        SelectObject(surface.dc, old);
    }
    let (ascent, ink_top) = font_metrics(compatible, font);
    Some(Word {
        surface,
        ascent,
        ink_top,
    })
}

fn draw_text(dc: HDC, font: HFONT, color: COLORREF, mut rect: RECT, flags: u32, text: &[u16]) {
    // SAFETY: DC y fuente válidos; el texto y el rectángulo viven durante la llamada.
    unsafe {
        let old = SelectObject(dc, font);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            flags | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
}

// ---------------------------------------------------------------------------------------------
// Caché
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    width: i32,
    height: i32,
    compact: bool,
    transparent: bool,
    background: u32,
    text: u32,
    accent: u32,
    /// Huella de los nombres de tecla, el estado y la barra de estado.
    content: u64,
    /// Cifras que hay que reservar en la cabecera (ver [`header_fit`]): parte entera del KPS,
    /// decimales y cifras de MAX./TOT. Si cambian, se recalculan los tamaños de la cabecera.
    fit: u32,
    /// Imágenes: fondo con color clave (ver [`Extras::keyed`]) y celdas con imagen.
    keyed: bool,
    cells: u32,
}

/// Cifras reservadas en la cabecera: parte entera del KPS (al menos 2), decimales configurados y
/// cifras de las estadísticas (al menos 6). Con esto el tamaño del texto no cambia con cada
/// pulsación, solo cuando un número gana una cifra.
fn header_fit(view: &View) -> u32 {
    let snap = view.snapshot;
    let (int, decimals) = match view.kps_text {
        Some(text) => {
            let (int, dec) = split_decimal(text);
            (int.len(), dec.len().saturating_sub(1))
        }
        None => (digits_of(u64::from(snap.kps)).len(), 0),
    };
    let stats = digits_of(snap.total)
        .len()
        .max(digits_of(u64::from(snap.max_kps)).len());
    (int.clamp(2, 255) as u32)
        | ((decimals.min(255) as u32) << 8)
        | ((stats.clamp(6, 255) as u32) << 16)
}

impl CacheKey {
    fn new(width: i32, height: i32, view: &View) -> CacheKey {
        let mut h = DefaultHasher::new();
        view.labels.hash(&mut h);
        view.hint.hash(&mut h);
        view.header_words.hash(&mut h);
        view.keys.hash(&mut h);
        view.lines.hash(&mut h);
        view.cols.hash(&mut h);
        view.spans.hash(&mut h);
        view.config.vertical.hash(&mut h);
        view.tabs.hash(&mut h);
        view.active_tab.hash(&mut h);
        crate::i18n::lang().hash(&mut h);
        view.edit.hash(&mut h);
        view.device_kps.is_some().hash(&mut h);
        overlay(view.config).hash(&mut h);
        match view.status {
            Status::Active => 0u8.hash(&mut h),
            Status::Inactive => 1u8.hash(&mut h),
            Status::Binding(prompt) => {
                2u8.hash(&mut h);
                prompt.hash(&mut h);
            }
        }
        let cfg = view.config;
        CacheKey {
            width,
            height,
            compact: cfg.compact,
            transparent: cfg.transparent_background,
            background: cfg.background_color,
            text: cfg.text_color,
            accent: cfg.accent_color,
            content: h.finish(),
            fit: header_fit(view),
            keyed: view.extras.keyed(),
            cells: view.extras.cell_mask(),
        }
    }
}

/// Fuente GDI propia (se libera al destruirse).
struct OwnedFont(HFONT);

impl Drop for OwnedFont {
    fn drop(&mut self) {
        // SAFETY: fuente propia; nunca queda seleccionada en un DC (se restaura la original).
        unsafe { DeleteObject(self.0) };
    }
}

/// Textos de la barra de estado con el KPS por dispositivo.
struct DeviceSplit {
    keyboard: Word,
    mouse: Word,
    suffix: Word,
    digits: Digits,
}

struct Cache {
    key: CacheKey,
    layout: Layout,
    key_count: usize,
    show_tiles: bool,
    palette: Palette,
    ghost_font: OwnedFont,
    split: Option<DeviceSplit>,
    /// Límite derecho del KPS por dispositivo: justo antes del recordatorio del atajo (o el borde
    /// de la barra de estado si no se muestra).
    split_right: i32,
    idle: Surface,
    pressed: Surface,
    head: Header,
    value_idle: Digits,
    value_pressed: Digits,
    small_idle: Digits,
    small_pressed: Digits,
    /// Números de las celdas con imagen (sobre el color clave).
    value_key: Digits,
    small_key: Digits,
    /// Fuentes conservadas para los extras y las tiras de colores del mapa de calor.
    fonts: Fonts,
    extra_font: OwnedFont,
    /// La misma, más pequeña: duración de la pulsación cuando no cabe junto al nombre.
    extra_small_font: OwnedFont,
    smooth: bool,
}

/// Cabecera: KPS (parte entera y decimales), rótulo «KPS» y la columna derecha MAX. / TOT.
/// (rótulo encima del valor, ambos alineados a la derecha).
///
/// Proporciones fijas respecto a los tamaños de siempre: parte entera y valores de MAX./TOT. al
/// 100 %, decimales al 75 % de la parte entera y rótulos MAX./TOT. al 50 % de su valor. Si no caben
/// en la ventana, cada grupo se reduce entero (manteniendo sus proporciones) en lugar de
/// recortarse o solaparse.
struct Header {
    big: Digits,
    dec: Digits,
    kps_word: Word,
    values: Digits,
    max_label: Word,
    total_label: Word,
    /// Límite derecho del grupo del KPS (la columna de estadísticas empieza después).
    left_limit: i32,
    /// «KPS» encima de los decimales en lugar de detrás: solo cuando detrás no cabe (así la
    /// parte entera conserva su tamaño). `Some(separación vertical)`.
    kps_above: Option<i32>,
    /// Líneas base: rótulo MAX., valor MAX., rótulo TOT., valor TOT.
    baselines: [i32; 4],
    /// Tamaño (px) de la parte entera (los decimales, al 75 %): tiras de color del mapa de calor.
    big_px: f32,
}

fn build_header(
    dc: HDC,
    lay: &Layout,
    view: &View,
    fit: u32,
    pal: &Palette,
    smooth: bool,
    face: &[u16],
) -> Option<Header> {
    let h = lay.header;
    let (hw, hh) = ((h.right - h.left).max(1), (h.bottom - h.top).max(1));
    let int_n = (fit & 0xFF) as i32;
    let decimals = ((fit >> 8) & 0xFF) as i32;
    let stat_n = ((fit >> 16) & 0xFF) as i32;
    let font = |px: f32, weight: u32| OwnedFont(make_font(px, weight, smooth, face));

    // Columna derecha.
    let mut scale = 1.0f32;
    let mut right = None;
    for _ in 0..4 {
        let value_font = font(lay.label * scale, FW_SEMIBOLD);
        let label_font = font(lay.label * 0.5 * scale, FW_SEMIBOLD);
        let values = make_digits(dc, value_font.0, pal.muted, pal.background)?;
        let words = view.header_words;
        let max_label = make_word(dc, label_font.0, pal.muted, pal.background, words[0])?;
        let total_label = make_word(dc, label_font.0, pal.muted, pal.background, words[1])?;
        let col_w = (values.digit_w() * stat_n)
            .max(max_label.surface.width)
            .max(total_label.surface.width);
        let (val_ink, lab_ink) = (values.ink(), max_label.ink());
        let inner_gap = (val_ink / 4).max(2);
        let between = (val_ink / 2).max(3);
        let stack = 2 * (lab_ink + inner_gap + val_ink) + between;
        let fits = (hw as f32 * 0.45 / col_w as f32).min(hh as f32 / stack as f32);
        let done = fits >= 1.0;
        right = Some((
            values,
            max_label,
            total_label,
            col_w,
            lab_ink,
            inner_gap,
            val_ink,
            between,
            stack,
        ));
        if done {
            break;
        }
        scale *= (fits * 0.97).max(0.2);
    }
    let (values, max_label, total_label, col_w, lab_ink, inner_gap, val_ink, between, stack) =
        right?;
    let y0 = h.top + (hh - stack).max(0) / 2;
    let b0 = y0 + lab_ink;
    let b1 = b0 + inner_gap + val_ink;
    let b2 = b1 + between + lab_ink;
    let b3 = b2 + inner_gap + val_ink;
    let left_limit = (h.right - col_w - 2 * lay.gap).max(h.left + 1);

    // Grupo del KPS: parte entera + decimales (75 %) + «KPS».
    let avail = (left_limit - h.left).max(1);
    // Primero se cambia la distribución (en ventanas estrechas, «KPS» encima de los decimales) y
    // solo si tampoco cabe se reduce el grupo entero, con sus proporciones.
    let mut scale = 1.0f32;
    let mut left = None;
    let mut kps_above = None;
    for _ in 0..4 {
        let big = make_digits(
            dc,
            font(lay.big * scale, FW_BOLD).0,
            pal.text,
            pal.background,
        )?;
        let dec = make_digits(
            dc,
            font(lay.big * 0.75 * scale, FW_BOLD).0,
            pal.text,
            pal.background,
        )?;
        let kps_word = make_word(
            dc,
            font(lay.label * scale, FW_SEMIBOLD).0,
            pal.accent,
            pal.background,
            "KPS",
        )?;
        let dec_w = if decimals > 0 {
            dec.dot_w() + dec.digit_w() * decimals
        } else {
            0
        };
        let int_w = big.digit_w() * int_n;
        let kps_w = kps_word.surface.width;
        let fits_side = avail as f32 / (int_w + dec_w + lay.gap + kps_w).max(1) as f32;
        // «KPS» encima de los decimales: cabe si no sube por encima de la cabecera.
        let baseline = h.top + (hh - big.height) / 2 + big.ascent;
        let gap_v = (dec.ink() / 6).max(2);
        let above_ok = decimals > 0 && baseline - dec.ink() - gap_v - kps_word.ink() >= h.top;
        let fits_above = if above_ok {
            avail as f32 / (int_w + dec_w.max(kps_w)).max(1) as f32
        } else {
            0.0
        };
        left = Some((big, dec, kps_word, lay.big * scale));
        if fits_side >= 1.0 {
            kps_above = None;
            break;
        }
        if fits_above >= 1.0 {
            kps_above = Some(gap_v);
            break;
        }
        kps_above = (fits_above > fits_side).then_some(gap_v);
        scale *= (fits_side.max(fits_above) * 0.97).max(0.2);
    }
    let (big, dec, kps_word, big_px) = left?;
    Some(Header {
        big_px,
        big,
        dec,
        kps_word,
        values,
        max_label,
        total_label,
        left_limit,
        kps_above,
        baselines: [b0, b1, b2, b3],
    })
}

#[derive(Clone, Copy)]
struct Palette {
    background: COLORREF,
    text: COLORREF,
    accent: COLORREF,
    muted: COLORREF,
    tile: COLORREF,
    on_accent: COLORREF,
}

impl Palette {
    fn new(cfg: &Config, keyed: bool) -> Palette {
        Palette {
            background: if cfg.transparent_background || keyed {
                COLOR_KEY
            } else {
                colorref(cfg.background_color)
            },
            text: colorref(cfg.text_color),
            accent: colorref(cfg.accent_color),
            muted: blend(cfg.text_color, cfg.background_color, 0.45),
            tile: blend(cfg.background_color, cfg.text_color, 0.10),
            on_accent: on_color(cfg.accent_color),
        }
    }
}

/// Icono de ratón (cuerpo redondeado con la separación de los botones) en la esquina superior
/// izquierda de la celda, para distinguir las entradas del ratón de las teclas.
fn draw_mouse_icon(dc: HDC, cell: RECT, color: COLORREF) {
    let w = cell.right - cell.left;
    let h = cell.bottom - cell.top;
    if w < 30 || h < 24 {
        return; // celda demasiado pequeña: el nombre («MB4», «Scroll ↑») ya lo identifica
    }
    let size = ((w.min(h) as f32) * 0.24).clamp(9.0, 22.0) as i32;
    let body_w = (size * 2 / 3).max(6);
    let x = cell.left + (size / 3).max(3);
    let y = cell.top + (size / 3).max(3);
    let stroke = (size / 10).max(1);
    // SAFETY: DC válido; el lápiz creado se deselecciona y se libera antes de salir; el pincel
    // nulo es un objeto de stock.
    unsafe {
        let pen: HPEN = CreatePen(PS_SOLID, stroke, color);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        RoundRect(dc, x, y, x + body_w, y + size, body_w, body_w);
        let cx = x + body_w / 2;
        MoveToEx(dc, cx, y + 1, std::ptr::null_mut());
        LineTo(dc, cx, y + size * 2 / 5);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }
}

/// Contorno punteado (modo «Organizar entradas»).
fn draw_dotted_outline(dc: HDC, r: RECT, color: COLORREF, radius: i32) {
    // SAFETY: igual que en `draw_mouse_icon`.
    unsafe {
        let pen: HPEN = CreatePen(PS_DOT, 1, color);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }
}

/// Contorno sólido de grosor `width` (resalte de la pestaña de destino de un arrastre).
fn solid_outline(dc: HDC, r: RECT, color: COLORREF, width: i32) {
    // SAFETY: igual que en `draw_mouse_icon`.
    unsafe {
        let pen: HPEN = CreatePen(PS_SOLID, width.max(1), color);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        windows_sys::Win32::Graphics::Gdi::Rectangle(dc, r.left, r.top, r.right, r.bottom);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }
}

fn tile_radius(r: RECT) -> i32 {
    ((r.right - r.left).min(r.bottom - r.top) / 5).max(4)
}

/// Dibuja la capa estática (sin números). `pressed` = variante con todas las teclas pulsadas.
fn draw_static(
    s: &Surface,
    lay: &Layout,
    view: &View,
    fonts: &Fonts,
    pal: &Palette,
    pressed: bool,
) {
    let compact = view.config.compact;
    let n = view.labels.len().min(lay.cells.len());
    let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
    s.fill(pal.background);
    // SAFETY: DC propio de la superficie; se restauran los objetos originales al terminar.
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        let old_brush = SelectObject(s.dc, brush);
        let old_pen = SelectObject(s.dc, GetStockObject(NULL_PEN));
        let k = lay.keys;
        match view.status {
            Status::Binding(prompt) => {
                SetDCBrushColor(s.dc, pal.tile);
                let radius = ((k.bottom - k.top) / 5).max(4);
                RoundRect(
                    s.dc,
                    k.left,
                    k.top,
                    k.right + 1,
                    k.bottom + 1,
                    radius,
                    radius,
                );
                draw_text(s.dc, fonts.name, pal.accent, k, center, prompt);
            }
            _ if n == 0 => {
                let text: Vec<u16> = tr(T::NoEntries).encode_utf16().collect();
                draw_text(s.dc, fonts.name, pal.muted, k, center, &text);
            }
            _ => {
                for (i, label) in view.labels.iter().enumerate().take(n) {
                    let t = tile(lay, i, compact);
                    let r = t.rect;
                    let radius = tile_radius(r);
                    let (fill, fg) = if view.extras.cell_mask() & (1 << i) != 0 {
                        // Celda con imagen: la imagen se compone debajo (ver `compose`).
                        (COLOR_KEY, pal.text)
                    } else if pressed {
                        (pal.accent, pal.on_accent)
                    } else {
                        (pal.tile, pal.muted)
                    };
                    SetDCBrushColor(s.dc, fill);
                    RoundRect(
                        s.dc,
                        r.left,
                        r.top,
                        r.right + 1,
                        r.bottom + 1,
                        radius,
                        radius,
                    );
                    draw_text(s.dc, fonts.name, fg, t.name, center, label);
                    if view.keys.get(i).is_some_and(|k| !k.is_keyboard()) {
                        draw_mouse_icon(s.dc, r, fg);
                    }
                    if view.edit {
                        draw_dotted_outline(s.dc, r, pal.accent, radius);
                    }
                }
            }
        }

        // Barra de pestañas: solo nombres, sin botones de cerrar ni de tamaño.
        if view.tabs.len() >= 2 {
            let tab_font = make_font(
                lay.tab_text,
                FW_SEMIBOLD,
                view.config.transparent_background || view.extras.keyed(),
                &crate::win::wide("Segoe UI"),
            );
            for (i, rect) in lay.tabs.iter().enumerate() {
                let Some(name) = view.tabs.get(i) else { break };
                let is_active = i == view.active_tab;
                let r = *rect;
                let radius = ((r.bottom - r.top) / 3).max(3);
                SetDCBrushColor(s.dc, if is_active { pal.tile } else { pal.background });
                RoundRect(
                    s.dc,
                    r.left,
                    r.top,
                    r.right + 1,
                    r.bottom + radius,
                    radius,
                    radius,
                );
                if is_active {
                    let bar = RECT {
                        top: r.bottom - 3,
                        ..r
                    };
                    SetDCBrushColor(s.dc, pal.accent);
                    FillRect(s.dc, &bar, GetStockObject(DC_BRUSH) as HBRUSH);
                } else {
                    draw_dotted_outline(
                        s.dc,
                        RECT {
                            bottom: r.bottom + 1,
                            ..r
                        },
                        pal.tile,
                        radius,
                    );
                }
                let text = RECT {
                    left: r.left + 4,
                    right: r.right - 4,
                    bottom: r.bottom - 2,
                    ..r
                };
                draw_text(
                    s.dc,
                    tab_font,
                    if is_active { pal.text } else { pal.muted },
                    text,
                    center,
                    name,
                );
            }
            DeleteObject(tab_font);
        }

        let active = !matches!(view.status, Status::Inactive);
        let dot = if active { 0x0050_C878 } else { 0x0040_40E0 };
        if let Some(st) = lay.status {
            let d = ((st.bottom - st.top) as f32 * 0.42) as i32;
            let cy = (st.top + st.bottom) / 2;
            SetDCBrushColor(s.dc, dot);
            Ellipse(s.dc, st.left, cy - d / 2, st.left + d, cy - d / 2 + d);
            let text_rect = RECT {
                left: st.left + d + lay.gap,
                ..st
            };
            let half = RECT {
                right: st.left + (st.right - st.left) * 3 / 5,
                ..text_rect
            };
            let msg = match view.status {
                Status::Binding(_) => Some(tr(T::StatusBinding)),
                Status::Inactive => Some(tr(T::StatusInactive)),
                Status::Active if view.edit => Some(tr(T::StatusArranging)),
                // Con teclado y ratón, el texto se sustituye por el KPS de cada dispositivo
                // (dibujado en cada fotograma).
                Status::Active if view.device_kps.is_some() => None,
                Status::Active => Some(tr(T::StatusActive)),
            };
            let left = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
            if let Some(msg) = msg {
                let msg: Vec<u16> = msg.encode_utf16().collect();
                let rect = if view.edit { text_rect } else { half };
                draw_text(s.dc, fonts.status, pal.muted, rect, left, &msg);
            }
            if !view.edit && !overlay(view.config) {
                let right = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
                draw_text(
                    s.dc,
                    fonts.status,
                    pal.muted,
                    RECT {
                        left: half.right,
                        ..st
                    },
                    right,
                    view.hint,
                );
            }
        } else if !active {
            // Modo compacto: solo un punto rojo si la captura no funciona.
            let d = (s.height / 12).max(6);
            SetDCBrushColor(s.dc, dot);
            Ellipse(s.dc, s.width - d - 3, 3, s.width - 3, 3 + d);
        }
        SelectObject(s.dc, old_pen);
        SelectObject(s.dc, old_brush);
    }
}

/// Modo superpuesto: «Fondo transparente» y «Sin bordes» activados a la vez. En él no se dibujan
/// los contadores por dispositivo (teclado KPS / ratón CPS) ni el recordatorio del atajo de
/// ocultar; con solo una de las dos opciones se muestran como siempre.
fn overlay(cfg: &crate::config::Config) -> bool {
    cfg.transparent_background && cfg.borderless
}

/// Zona izquierda de la barra de estado (tras el punto), donde va el KPS por dispositivo.
fn status_text_rect(lay: &Layout) -> Option<RECT> {
    let st = lay.status?;
    let d = ((st.bottom - st.top) as f32 * 0.42) as i32;
    Some(RECT {
        left: st.left + d + lay.gap,
        right: st.left + (st.right - st.left) * 3 / 5,
        ..st
    })
}

fn build_cache(compatible: HDC, key: CacheKey, view: &View, face: &[u16]) -> Option<Cache> {
    let cfg = view.config;
    let n = view.labels.len();
    let lay = layout(
        key.width,
        key.height,
        cfg.compact,
        view.lines,
        view.cols,
        view.spans,
        cfg.vertical,
        view.tabs.len(),
    );
    let smooth = cfg.transparent_background || key.keyed;
    let fonts = Fonts::new(&lay, smooth, face);
    let pal = Palette::new(cfg, key.keyed);

    let idle = Surface::new(compatible, key.width, key.height)?;
    let pressed = Surface::new(compatible, key.width, key.height)?;
    draw_static(&idle, &lay, view, &fonts, &pal, false);
    draw_static(&pressed, &lay, view, &fonts, &pal, true);

    let split = match (view.device_kps, lay.status, &view.status) {
        (Some(_), Some(_), Status::Active) if !view.edit && !overlay(cfg) => Some(DeviceSplit {
            keyboard: make_word(
                compatible,
                fonts.status,
                pal.muted,
                pal.background,
                &format!("{}: ", tr(T::DeviceKeyboard)),
            )?,
            // «Teclado: N KPS  ·  Ratón: N CPS» (pulsaciones y clics por segundo).
            mouse: make_word(
                compatible,
                fonts.status,
                pal.muted,
                pal.background,
                &format!(" KPS  ·  {}: ", tr(T::DeviceMouse)),
            )?,
            suffix: make_word(compatible, fonts.status, pal.muted, pal.background, " CPS")?,
            digits: make_digits(compatible, fonts.status, pal.text, pal.background)?,
        }),
        _ => None,
    };
    let split_right = lay.status.map_or(0, |st| {
        if view.edit || overlay(cfg) {
            st.right
        } else {
            st.right - measure(compatible, fonts.status, view.hint).0 - lay.gap * 2
        }
    });

    Some(Cache {
        key,
        key_count: n.min(lay.cells.len()),
        show_tiles: n > 0 && !matches!(view.status, Status::Binding(_)),
        palette: pal,
        ghost_font: OwnedFont(make_font(lay.name, FW_SEMIBOLD, smooth, face)),
        extra_font: OwnedFont(make_font(
            (lay.small * 0.85).max(lay.status_text * 0.8),
            FW_SEMIBOLD,
            smooth,
            face,
        )),
        extra_small_font: OwnedFont(make_font(
            (lay.small * 0.85).max(lay.status_text * 0.8) * 0.75,
            FW_SEMIBOLD,
            smooth,
            face,
        )),
        smooth,
        split,
        split_right,
        head: build_header(compatible, &lay, view, key.fit, &pal, smooth, face)?,
        value_idle: make_digits(compatible, fonts.value, pal.text, pal.tile)?,
        value_pressed: make_digits(compatible, fonts.value, pal.on_accent, pal.accent)?,
        small_idle: make_digits(compatible, fonts.small, pal.muted, pal.tile)?,
        small_pressed: make_digits(compatible, fonts.small, pal.on_accent, pal.accent)?,
        value_key: make_digits(compatible, fonts.value, pal.text, COLOR_KEY)?,
        small_key: make_digits(compatible, fonts.small, pal.text, COLOR_KEY)?,
        fonts,
        idle,
        pressed,
        layout: lay,
    })
}

// ---------------------------------------------------------------------------------------------
// Funciones 2.0.0: extras sobre el overlay y composición con imágenes
// ---------------------------------------------------------------------------------------------

fn fill_rect(dc: HDC, r: RECT, color: COLORREF) {
    // SAFETY: DC válido; DC_BRUSH es un objeto de stock.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &r, GetStockObject(DC_BRUSH) as HBRUSH);
    }
}

/// Dibuja duración de pulsación, gráfica en vivo, balance de manos, panel de tapping y destello.
fn draw_extras(dc: HDC, c: &Cache, view: &View, kps_end: i32, width: i32, height: i32) {
    let ex = &view.extras;
    let lay = &c.layout;
    let pal = &c.palette;
    let compact = view.config.compact;

    // Duración de la última pulsación, en la esquina superior derecha de cada celda. Si no cabe
    // a la derecha del nombre (centrado), se usa la fuente pequeña; si tampoco cabe, va a la
    // esquina inferior derecha (en modo compacto no hay fila de abajo y se queda arriba).
    if let (Some(holds), true) = (ex.holds, c.show_tiles) {
        for (i, hold) in holds.iter().enumerate().take(c.key_count) {
            let Some(ms) = hold else { continue };
            let r = lay.cells[i];
            let text: Vec<u16> = crate::features::format_hold(*ms).encode_utf16().collect();
            let pressed = view.held & (1 << i) != 0 && c.key.cells & (1 << i) == 0;
            let color = if pressed { pal.on_accent } else { pal.muted };
            let label_w = view
                .labels
                .get(i)
                .map_or(0, |l| measure(dc, c.fonts.name, l).0);
            let cell_w = r.right - r.left;
            let free = (cell_w - label_w) / 2 - (cell_w / 12).max(8);
            let fits = |font: HFONT| measure(dc, font, &text).0 <= free;
            let (font, bottom) = if fits(c.extra_font.0) {
                (c.extra_font.0, false)
            } else {
                (
                    c.extra_small_font.0,
                    !compact && !fits(c.extra_small_font.0),
                )
            };
            let tile_h = (r.bottom - r.top) as f32;
            let area = if bottom {
                RECT {
                    left: r.left + 3,
                    top: r.top + (tile_h * 0.76) as i32,
                    right: r.right - 4,
                    bottom: r.bottom - 2,
                }
            } else {
                RECT {
                    left: r.left + 3,
                    top: r.top + 1,
                    right: r.right - 4,
                    bottom: r.top + (tile_h * if compact { 0.36 } else { 0.30 }) as i32,
                }
            };
            let valign = if bottom { DT_BOTTOM } else { DT_TOP };
            draw_text(
                dc,
                font,
                color,
                area,
                DT_RIGHT | valign | DT_SINGLELINE,
                &text,
            );
        }
    }

    // Gráfica de KPS en vivo: entre el número grande y la columna MAX./TOT.
    if let Some(samples) = ex.graph {
        let h = lay.header;
        let area = RECT {
            left: kps_end + lay.gap * 2,
            right: c.head.left_limit - lay.gap,
            top: h.top + (h.bottom - h.top) / 5,
            bottom: h.bottom - (h.bottom - h.top) / 5,
        };
        draw_graph(dc, area, samples, pal);
    }

    // Balance entre manos: en la barra de estado (a la derecha) o, sin barra, abajo a la derecha.
    if let Some(text) = ex.hands {
        // En la barra de estado, con la misma fuente que el texto de estado (la de los extras es
        // más alta que la barra en ventanas grandes y se cortaba por abajo).
        let (area, font) = match lay.status {
            Some(st) => {
                let r = RECT {
                    left: st.left + (st.right - st.left) * 3 / 5,
                    ..st
                };
                fill_rect(dc, r, pal.background);
                (r, c.fonts.status)
            }
            None => (
                RECT {
                    left: 0,
                    top: height - (height / 7).max(12),
                    right: width - 4,
                    bottom: height - 1,
                },
                c.extra_font.0,
            ),
        };
        draw_text(
            dc,
            font,
            pal.text,
            area,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            text,
        );
    }

    // Prueba de tapping: panel sobre la zona de las teclas.
    if let Some(lines) = ex.tap.filter(|l| !l.is_empty()) {
        let k = lay.keys;
        let panel = if k.bottom - k.top < 40 {
            RECT {
                top: lay.header.top,
                ..k
            }
        } else {
            k
        };
        let (pw, ph) = (panel.right - panel.left, panel.bottom - panel.top);
        let radius = (ph / 6).clamp(4, 14);
        // SAFETY: DC válido; se restauran el pincel y el lápiz.
        unsafe {
            let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(dc, pal.tile);
            RoundRect(
                dc,
                panel.left,
                panel.top,
                panel.right + 1,
                panel.bottom + 1,
                radius,
                radius,
            );
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
        }
        solid_outline(dc, panel, pal.accent, 2);
        let n = lines.len() as i32;
        let line_h = ph / (n + 1).max(2);
        let big_px = (line_h as f32 * 1.25).min(pw as f32 / 9.0);
        let small_px = (line_h as f32 * 0.62).min(pw as f32 / 24.0);
        let big = OwnedFont(make_font(
            big_px,
            FW_BOLD,
            c.smooth,
            &crate::win::wide("Segoe UI"),
        ));
        let small = OwnedFont(make_font(
            small_px,
            FW_SEMIBOLD,
            c.smooth,
            &crate::win::wide("Segoe UI"),
        ));
        let first_h = (line_h as f32 * 1.6) as i32;
        let total = first_h + line_h * (n - 1);
        let mut y = panel.top + (ph - total).max(0) / 2;
        for (j, line) in lines.iter().enumerate() {
            let (font, lh, color) = if j == 0 {
                (big.0, first_h, pal.accent)
            } else {
                (small.0, line_h, pal.text)
            };
            let r = RECT {
                left: panel.left + 6,
                right: panel.right - 6,
                top: y,
                bottom: y + lh,
            };
            draw_text(
                dc,
                font,
                color,
                r,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                line,
            );
            y += lh;
        }
    }

    // Destello de récord: marco del color de acento.
    if ex.flash > 0.0 {
        let t = ((width.min(height) / 25).max(3) as f32 * ex.flash.min(1.0)).round() as i32;
        if t > 0 {
            solid_outline(
                dc,
                RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                pal.accent,
                t,
            );
        }
    }
}

/// Línea del KPS total de los últimos segundos (escala automática, mínimo 5 KPS).
fn draw_graph(dc: HDC, area: RECT, samples: &[f32], pal: &Palette) {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w < 24 || h < 8 || samples.len() < 2 {
        return;
    }
    let max = samples.iter().copied().fold(5.0f32, f32::max);
    let n = samples.len() as f32 - 1.0;
    let points: Vec<windows_sys::Win32::Foundation::POINT> = samples
        .iter()
        .enumerate()
        .map(|(i, &v)| windows_sys::Win32::Foundation::POINT {
            x: area.left + (i as f32 / n * (w - 1) as f32).round() as i32,
            y: area.bottom - 1 - (v.max(0.0) / max * (h - 2) as f32).round() as i32,
        })
        .collect();
    let thick = (h / 14).clamp(1, 3);
    // SAFETY: DC válido; lápices propios liberados tras restaurar el original.
    unsafe {
        let base = CreatePen(PS_SOLID as _, 1, pal.muted);
        let old = SelectObject(dc, base);
        MoveToEx(dc, area.left, area.bottom - 1, std::ptr::null_mut());
        LineTo(dc, area.right, area.bottom - 1);
        let line = CreatePen(PS_SOLID as _, thick, pal.accent);
        SelectObject(dc, line);
        windows_sys::Win32::Graphics::Gdi::Polyline(dc, points.as_ptr(), points.len() as i32);
        SelectObject(dc, old);
        DeleteObject(base);
        DeleteObject(line);
    }
}

/// Capa de imágenes: fondo, imagen de cada celda (con el tinte del mapa de calor y el resaltado
/// de pulsación) y, encima, todo lo dibujado salvo el color clave.
fn compose(base: &Surface, back: &Surface, c: &Cache, view: &View, width: i32, height: i32) {
    let pal = &c.palette;
    let full = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    base.fill(if view.config.transparent_background {
        COLOR_KEY
    } else {
        colorref(view.config.background_color)
    });
    if let Some(bg) = view.extras.background {
        bg.draw_cover(base.dc, full);
    }
    if c.show_tiles {
        for (i, cell) in view.extras.cells.iter().enumerate().take(c.key_count) {
            let Some(frame) = cell else { continue };
            let r = c.layout.cells[i];
            frame.draw_cover(base.dc, r);
            if let Some(rgb) = view.extras.heat_keys.and_then(|h| h.get(i).copied()) {
                crate::media::tint(base.dc, r, rgb, 90);
            }
            if view.held & (1 << i) != 0 {
                crate::media::tint(base.dc, r, rgb_from_colorref(pal.accent), 110);
                solid_outline(base.dc, r, pal.accent, 3);
            }
        }
    }
    // SAFETY: DC válidos del mismo tamaño.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::TransparentBlt(
            base.dc, 0, 0, width, height, back.dc, 0, 0, width, height, COLOR_KEY,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Renderizador
// ---------------------------------------------------------------------------------------------

pub struct Renderer {
    back: Option<Surface>,
    cache: Option<Cache>,
    face: Vec<u16>,
    /// Capa de composición con las imágenes (solo con imágenes activas).
    base: Option<Surface>,
    /// Tiras de dígitos de los colores del mapa de calor: ((color, fondo, tipo), tira).
    heat: Vec<((u32, COLORREF, u8), Digits)>,
    /// Copia del último fotograma para la salida de OBS.
    capture: Option<crate::media::Frame>,
    /// El último fotograma terminó en `base` (si no, en `back`).
    final_base: bool,
}

impl Default for Renderer {
    fn default() -> Self {
        Renderer {
            back: None,
            cache: None,
            face: crate::win::wide("Segoe UI"),
            base: None,
            heat: Vec::new(),
            capture: None,
            final_base: false,
        }
    }
}

/// Tipos de tira de color: número de celda, parte entera y decimales de la cifra grande.
const HEAT_VALUE: u8 = 0;
const HEAT_BIG: u8 = 1;
const HEAT_DEC: u8 = 2;
/// Tiras de color conservadas al empezar cada fotograma (los colores se cuantizan a 5 bits por
/// canal; dentro de un fotograma pueden añadirse algunas más, una por celda como mucho).
const MAX_HEAT_STRIPS: usize = 96;

/// Índice de la tira de dígitos de color `rgb` sobre `bg` (la crea si no existe).
fn heat_strip(
    heat: &mut Vec<((u32, COLORREF, u8), Digits)>,
    dc: HDC,
    c: &Cache,
    face: &[u16],
    rgb: u32,
    bg: COLORREF,
    kind: u8,
) -> Option<usize> {
    let rgb = rgb & 0xF8F8F8;
    if let Some(i) = heat.iter().position(|(k, _)| *k == (rgb, bg, kind)) {
        return Some(i);
    }
    let fg = colorref(rgb);
    let digits = match kind {
        HEAT_VALUE => make_digits(dc, c.fonts.value, fg, bg)?,
        _ => {
            let px = if kind == HEAT_BIG {
                c.head.big_px
            } else {
                c.head.big_px * 0.75
            };
            let font = OwnedFont(make_font(px, FW_BOLD, c.smooth, face));
            make_digits(dc, font.0, fg, bg)?
        }
    };
    heat.push(((rgb, bg, kind), digits));
    Some(heat.len() - 1)
}

/// Entrada que se apartaría al soltar: su celda se muestra vacía y, en su sitio nuevo, una copia
/// tenue (o una barra, si es una fila o columna que aún no existe).
fn draw_moved(dc: HDC, source: RECT, m: &Moved, label: &[u16], pal: &Palette, font: HFONT) {
    // SAFETY: DC del búfer trasero; se restauran el pincel y el lápiz originales.
    unsafe {
        let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        SetDCBrushColor(dc, pal.background);
        FillRect(dc, &source, GetStockObject(DC_BRUSH) as HBRUSH);
        draw_dotted_outline(dc, source, pal.muted, tile_radius(source));
        let r = m.to;
        if m.frame {
            let radius = tile_radius(r);
            SetDCBrushColor(dc, pal.tile);
            RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, radius, radius);
            draw_dotted_outline(dc, r, pal.accent, radius);
            let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
            draw_text(dc, font, pal.text, r, flags, label);
        } else {
            SetDCBrushColor(dc, pal.accent);
            FillRect(dc, &r, GetStockObject(DC_BRUSH) as HBRUSH);
        }
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
}

/// Capa del arrastre: hueco en la celda de origen, barra de inserción y copia flotante.
fn draw_drag(dc: HDC, source: RECT, drag: &DragView, pal: &Palette, font: HFONT) {
    let radius = tile_radius(source);
    // SAFETY: DC del búfer trasero; se restauran el pincel y el lápiz originales.
    unsafe {
        let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        // Hueco: fondo con contorno punteado.
        SetDCBrushColor(dc, pal.background);
        FillRect(dc, &source, GetStockObject(DC_BRUSH) as HBRUSH);
        draw_dotted_outline(dc, source, pal.muted, radius);
        let g = drag.ghost;
        let (fill, fg) = if drag.valid {
            (pal.accent, pal.on_accent)
        } else {
            (pal.tile, pal.muted)
        };
        SetDCBrushColor(dc, fill);
        RoundRect(dc, g.left, g.top, g.right + 1, g.bottom + 1, radius, radius);
        draw_dotted_outline(dc, g, pal.text, radius);
        draw_text(
            dc,
            font,
            fg,
            g,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            if drag.size.is_empty() {
                drag.label
            } else {
                &drag.size
            },
        );
        // La barra de inserción va encima de todo, con el color del texto (contrasta con el
        // fondo, las teclas y la copia flotante) y un borde de acento.
        if let (Some(cell), true) = (drag.indicator, drag.indicator_frame) {
            // Celda de destino: contorno (texto con borde de acento), sin tapar su contenido.
            let edges = |r: RECT, t: i32| {
                [
                    RECT {
                        bottom: r.top + t,
                        ..r
                    },
                    RECT {
                        top: r.bottom - t,
                        ..r
                    },
                    RECT {
                        right: r.left + t,
                        ..r
                    },
                    RECT {
                        left: r.right - t,
                        ..r
                    },
                ]
            };
            let outer = RECT {
                left: cell.left - 1,
                top: cell.top - 1,
                right: cell.right + 1,
                bottom: cell.bottom + 1,
            };
            SetDCBrushColor(dc, pal.accent);
            for e in edges(outer, 5) {
                FillRect(dc, &e, GetStockObject(DC_BRUSH) as HBRUSH);
            }
            SetDCBrushColor(dc, pal.text);
            for e in edges(cell, 3) {
                FillRect(dc, &e, GetStockObject(DC_BRUSH) as HBRUSH);
            }
        } else if let Some(bar) = drag.indicator {
            SetDCBrushColor(dc, pal.accent);
            let outer = RECT {
                left: bar.left - 1,
                top: bar.top - 1,
                right: bar.right + 1,
                bottom: bar.bottom + 1,
            };
            FillRect(dc, &outer, GetStockObject(DC_BRUSH) as HBRUSH);
            SetDCBrushColor(dc, pal.text);
            FillRect(dc, &bar, GetStockObject(DC_BRUSH) as HBRUSH);
        }
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
    }
}

impl Renderer {
    pub fn paint(&mut self, target: HDC, width: i32, height: i32, view: &View) {
        if width <= 0 || height <= 0 {
            return;
        }
        let key = CacheKey::new(width, height, view);
        if self.cache.as_ref().map_or(true, |c| c.key != key) {
            self.cache = None;
            self.heat.clear();
            self.cache = build_cache(target, key, view, &self.face);
        }
        let mut heat = std::mem::take(&mut self.heat);
        // La caché se vacía solo aquí, antes de pedir ninguna tira: los índices que devuelve
        // `heat_strip` tienen que seguir siendo válidos durante todo el fotograma.
        if heat.len() >= MAX_HEAT_STRIPS {
            heat.clear();
        }
        if self
            .back
            .as_ref()
            .map_or(true, |b| b.width != width || b.height != height)
        {
            self.back = None;
            self.back = Surface::new(target, width, height);
        }
        let (Some(c), Some(back)) = (&self.cache, &self.back) else {
            return;
        };
        let dc = back.dc;
        let snap = view.snapshot;
        let lay = &c.layout;
        let compact = view.config.compact;

        // SAFETY: copias entre DC válidos de superficies propias y el DC de destino de BeginPaint.
        unsafe { BitBlt(dc, 0, 0, width, height, c.idle.dc, 0, 0, SRCCOPY) };

        // Cabecera: KPS total + «KPS» + máximo y total.
        // Con «KPS con decimales» se dibuja la estimación fraccionaria ya formateada; si no, el
        // conteo entero exacto como siempre.
        // Los decimales van al 75 % del tamaño, sobre la misma línea base que la parte entera.
        let hd = &c.head;
        let h = lay.header;
        let left_area = RECT {
            right: hd.left_limit,
            ..h
        };
        let (int, dec) = match view.kps_text {
            Some(text) => split_decimal(text),
            None => (digits_of(u64::from(snap.kps)), Vec::new()),
        };
        // Mapa de calor universal: la cifra grande con el color de su KPS.
        let heat_big = view.extras.heat_big.and_then(|rgb| {
            let b = heat_strip(
                &mut heat,
                target,
                c,
                &self.face,
                rgb,
                c.palette.background,
                HEAT_BIG,
            )?;
            let d = heat_strip(
                &mut heat,
                target,
                c,
                &self.face,
                rgb,
                c.palette.background,
                HEAT_DEC,
            )?;
            Some((b, d))
        });
        let (big, dec_digits) = match heat_big {
            Some((b, d)) => (&heat[b].1, &heat[d].1),
            None => (&hd.big, &hd.dec),
        };
        let int_w = big.draw_glyphs(dc, &int, left_area, Align::Left);
        let baseline = h.top + (h.bottom - h.top - hd.big.height) / 2 + hd.big.ascent;
        let dec_w = if dec.is_empty() {
            0
        } else {
            dec_digits.draw_on_baseline(dc, &dec, h.left + int_w, false, baseline, left_area)
        };
        // Fin del grupo «número + KPS» (la gráfica en vivo empieza después).
        let kps_end = match (hd.kps_above, dec.is_empty()) {
            (Some(_), false) => h.left + int_w + dec_w.max(hd.kps_word.surface.width),
            _ => h.left + int_w + dec_w + lay.gap + hd.kps_word.surface.width,
        };
        match (hd.kps_above, dec.is_empty()) {
            // Ventana estrecha: «KPS» encima de los decimales, alineado con ellos.
            (Some(gap_v), false) => hd.kps_word.draw_left_on_baseline(
                dc,
                h.left + int_w,
                baseline - hd.dec.ink() - gap_v,
                left_area,
            ),
            // «KPS» en su sitio de siempre: detrás del número, centrado en la banda superior.
            _ => hd.kps_word.draw(
                dc,
                RECT {
                    left: h.left + int_w + dec_w + lay.gap,
                    bottom: h.bottom - ((h.bottom - h.top) as f32 * 0.18) as i32,
                    ..left_area
                },
                Align::Left,
            ),
        }
        // MAX. / TOT.: rótulo encima del valor, alineados a la derecha.
        // Cada elemento se recorta a su franja visible (de la parte alta de las cifras o
        // mayúsculas a la línea base, más un margen para el punto): así el fondo de un texto
        // nunca tapa al de encima o al de debajo.
        let band = |baseline: i32, ink: i32| RECT {
            top: baseline - ink - 2,
            bottom: baseline + (ink / 5).max(2),
            ..h
        };
        for (i, label, value) in [
            (0, &hd.max_label, u64::from(snap.max_kps)),
            (2, &hd.total_label, snap.total),
        ] {
            let (lb, vb) = (hd.baselines[i], hd.baselines[i + 1]);
            label.draw_right_on_baseline(dc, h.right, lb, band(lb, label.ink()));
            hd.values.draw_on_baseline(
                dc,
                &digits_of(value),
                h.right,
                true,
                vb,
                band(vb, hd.values.ink()),
            );
        }

        // KPS por dispositivo en la barra de estado.
        if let (Some(split), Some((kb, ms)), Some(area)) =
            (&c.split, view.device_kps, status_text_rect(lay))
        {
            let area = RECT {
                right: c.split_right.max(area.left),
                ..area
            };
            let mut x = area.left;
            let put_word = |word: &Word, x: &mut i32| {
                word.draw(dc, RECT { left: *x, ..area }, Align::Left);
                *x += word.surface.width;
            };
            put_word(&split.keyboard, &mut x);
            x += split
                .digits
                .draw(dc, u64::from(kb), RECT { left: x, ..area }, Align::Left);
            put_word(&split.mouse, &mut x);
            x += split
                .digits
                .draw(dc, u64::from(ms), RECT { left: x, ..area }, Align::Left);
            put_word(&split.suffix, &mut x);
        }

        // Teclas.
        let dragged = view.drag.as_ref().map(|d| d.from);
        if c.show_tiles {
            for i in 0..c.key_count {
                if dragged == Some(i) {
                    continue; // su celda se dibuja como hueco
                }
                let t = tile(lay, i, compact);
                let pressed = view.held & (1 << i) != 0;
                if pressed {
                    let r = t.rect;
                    // SAFETY: igual que arriba; el rectángulo está dentro de ambas superficies.
                    unsafe {
                        BitBlt(
                            dc,
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            c.pressed.dc,
                            r.left,
                            r.top,
                            SRCCOPY,
                        )
                    };
                }
                let keyed_cell = c.key.cells & (1 << i) != 0;
                let (value, small) = if keyed_cell {
                    (&c.value_key, &c.small_key)
                } else if pressed {
                    (&c.value_pressed, &c.small_pressed)
                } else {
                    (&c.value_idle, &c.small_idle)
                };
                // Mapa de calor por tecla: su número con el color de su KPS.
                let bg = if keyed_cell {
                    COLOR_KEY
                } else if pressed {
                    c.palette.accent
                } else {
                    c.palette.tile
                };
                let heat_value = view
                    .extras
                    .heat_keys
                    .and_then(|colors| colors.get(i).copied())
                    .and_then(|rgb| {
                        heat_strip(&mut heat, target, c, &self.face, rgb, bg, HEAT_VALUE)
                    });
                let value = match heat_value {
                    Some(k) => &heat[k].1,
                    None => value,
                };
                let kps = snap.per_key_kps.get(i).copied().unwrap_or(0);
                value.draw(dc, u64::from(kps), t.value, Align::Center);
                if !compact {
                    let total = snap.per_key_total.get(i).copied().unwrap_or(0);
                    small.draw(dc, total, t.total, Align::Center);
                }
            }
        }

        if let Some(drag) = &view.drag {
            if c.show_tiles && drag.from < c.key_count {
                for m in drag.moved.iter().filter(|m| m.index < c.key_count) {
                    let label = view.labels.get(m.index).map_or(&[][..], Vec::as_slice);
                    draw_moved(dc, lay.cells[m.index], m, label, &c.palette, c.ghost_font.0);
                }
                draw_drag(dc, lay.cells[drag.from], drag, &c.palette, c.ghost_font.0);
            }
            // Soltar sobre otra pestaña mueve la entrada allí: la pestaña se resalta.
            if let Some(r) = drag.tab_target {
                solid_outline(dc, r, c.palette.accent, 3);
            }
        }
        if let Some(td) = &view.tab_drag {
            if let Some(r) = lay.tabs.get(td.from) {
                draw_dotted_outline(dc, *r, c.palette.text, 4);
            }
            if let Some(bar) = td.indicator {
                solid_outline(dc, bar, c.palette.text, (bar.right - bar.left).max(1));
            }
        }

        draw_extras(dc, c, view, kps_end, width, height);

        // Imágenes: se compone la capa de imágenes debajo de todo lo dibujado.
        let mut final_dc = dc;
        self.final_base = false;
        if c.key.keyed {
            if self
                .base
                .as_ref()
                .map_or(true, |b| b.width != width || b.height != height)
            {
                self.base = None;
                self.base = Surface::new(target, width, height);
            }
            if let Some(base) = &self.base {
                compose(base, back, c, view, width, height);
                final_dc = base.dc;
                self.final_base = true;
            }
        } else {
            self.base = None;
        }
        self.heat = heat;

        // SAFETY: igual que arriba.
        unsafe { BitBlt(target, 0, 0, width, height, final_dc, 0, 0, SRCCOPY) };
    }

    /// Último fotograma en RGBA (para OBS). Con `transparent`, el color clave pasa a ser
    /// transparente (alfa 0); el resto es opaco.
    pub fn snapshot_rgba(&mut self, transparent: bool) -> Option<(u32, u32, Vec<u8>)> {
        let src = if self.final_base {
            self.base.as_ref()?
        } else {
            self.back.as_ref()?
        };
        let (w, h) = (src.width, src.height);
        if self
            .capture
            .as_ref()
            .map_or(true, |f| f.width != w || f.height != h)
        {
            self.capture = crate::media::Frame::new(w, h);
        }
        let cap = self.capture.as_mut()?;
        // SAFETY: copia entre DC válidos del mismo tamaño.
        unsafe { BitBlt(cap.dc(), 0, 0, w, h, src.dc, 0, 0, SRCCOPY) };
        let key = (
            (COLOR_KEY & 0xFF) as u8,
            ((COLOR_KEY >> 8) & 0xFF) as u8,
            ((COLOR_KEY >> 16) & 0xFF) as u8,
        );
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for p in cap.pixels().chunks_exact(4) {
            // BGRA → RGBA.
            let (b, g, r) = (p[0], p[1], p[2]);
            let clear = transparent && (r, g, b) == key;
            out.extend_from_slice(&[r, g, b, if clear { 0 } else { 255 }]);
        }
        Some((w as u32, h as u32, out))
    }

    /// Libera los recursos GDI (al destruir la ventana).
    pub fn release(&mut self) {
        self.back = None;
        self.cache = None;
        self.base = None;
        self.heat.clear();
        self.capture = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_conversion_roundtrip() {
        assert_eq!(colorref(0x112233), 0x0033_2211);
        assert_eq!(rgb_from_colorref(colorref(0xABCDEF)), 0xABCDEF);
    }

    #[test]
    fn layout_stays_inside_window() {
        for &(w, h) in &[(120, 60), (380, 210), (1920, 300), (200, 900)] {
            for compact in [false, true] {
                for vertical in [false, true] {
                    for sizes in [
                        vec![1usize],
                        vec![2],
                        vec![4],
                        vec![16],
                        vec![4, 4, 3],
                        vec![1; 6],
                    ] {
                        let n: usize = sizes.iter().sum();
                        // Una entrada estirada (1,5 × 1) para comprobar que también cabe.
                        let mut spans = vec![layout::Span::default(); n];
                        spans[0] = layout::Span::new(6, 4);
                        let cols = layout::sequential_cols(&sizes, &spans);
                        let l = layout(w, h, compact, &sizes, &cols, &spans, vertical, 0);
                        assert!(l.header.top >= 0 && l.keys.bottom <= h && l.keys.right <= w);
                        assert!(l.keys.top >= l.header.bottom);
                        if let Some(s) = l.status {
                            assert!(s.top >= l.keys.bottom - 1 && s.bottom <= h);
                        }
                        assert_eq!(l.cells.len(), n);
                        for i in 0..n {
                            let t = tile(&l, i, compact);
                            assert!(t.rect.left >= l.keys.left && t.rect.right <= l.keys.right);
                            assert!(t.rect.top >= l.keys.top && t.rect.bottom <= l.keys.bottom);
                            assert!(t.value.top >= t.rect.top && t.value.bottom <= t.rect.bottom);
                        }
                        // La interfaz calcula los destinos con la misma geometría.
                        let (area, gap) = keys_area(w, h, compact, 0);
                        assert!(
                            tab_rects(w, h, compact, 1).is_empty(),
                            "una pestaña: sin barra"
                        );
                        // Con pestañas: la barra queda arriba, sin solaparse con el panel.
                        let lt = layout(w, h, compact, &sizes, &cols, &spans, vertical, 3);
                        let tabs = tab_rects(w, h, compact, 3);
                        assert_eq!(tabs.len(), 3);
                        for (i, t) in tabs.iter().enumerate() {
                            assert!(t.left >= 0 && t.right <= w && t.top >= 0, "{t:?}");
                            assert!(t.bottom <= lt.header.top, "{t:?} {}", lt.header.top);
                            if i > 0 {
                                assert!(t.left >= tabs[i - 1].right);
                            }
                        }
                        assert_eq!(keys_area(w, h, compact, 3).0, from_rect(lt.keys));
                        assert!(lt.keys.bottom <= h && lt.cells.len() == n);

                        assert_eq!(
                            (to_rect(area).left, to_rect(area).bottom, gap),
                            (l.keys.left, l.keys.bottom, l.gap)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn readable_text_on_accent() {
        assert_eq!(on_color(0xFFFFFF), 0x0014_1414);
        assert_eq!(on_color(0x000000), 0x00FF_FFFF);
    }
    #[test]
    fn kps_text_splits_into_integer_and_smaller_decimal_part() {
        assert_eq!(split_decimal("16.91"), (vec![1, 6], vec![10, 9, 1]));
        assert_eq!(split_decimal("0.000"), (vec![0], vec![10, 0, 0, 0]));
        assert_eq!(split_decimal("7.5"), (vec![7], vec![10, 5]));
        assert_eq!(split_decimal("12"), (vec![1, 2], vec![]));
        assert_eq!(digits_of(118_985), vec![1, 1, 8, 9, 8, 5]);
        assert_eq!(digits_of(0), vec![0]);
    }
}
