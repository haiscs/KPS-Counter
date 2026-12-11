//! Icono en el área de notificación y generación del icono de la aplicación.
//!
//! El icono de la bandeja garantiza que la aplicación nunca se ejecuta de forma oculta: sigue
//! visible aunque la ventana se oculte o ignore los clics, y da acceso al menú en todo momento.

use crate::win::wide;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, FillRect, GetDC, GetStockObject, ReleaseDC, SelectObject, SetBkMode,
    SetDCBrushColor, SetTextColor, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DC_BRUSH,
    DEFAULT_CHARSET, DT_CENTER, DT_SINGLELINE, DT_VCENTER, FW_BLACK, HBRUSH, OUT_DEFAULT_PRECIS,
    TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, GetSystemMetrics, SendMessageW, HICON, ICONINFO, ICON_BIG,
    ICON_SMALL, SM_CXICON, SM_CXSMICON, WM_SETICON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{LoadImageW, IMAGE_ICON, LR_DEFAULTCOLOR};

const TRAY_ID: u32 = 1;

pub struct Tray {
    small: HICON,
    big: HICON,
    added: bool,
}

/// Identificador del grupo de iconos incrustado en el ejecutable (ver `build.rs`, que lo genera a
/// partir de los archivos `.ico` de la carpeta `icon/`).
pub const APP_ICON_ID: u16 = 1;

/// Icono de la aplicación incrustado en el `.exe`, al tamaño pedido (Windows elige la imagen más
/// adecuada del grupo y la escala si hace falta). `None` si no se encuentra.
pub fn app_icon(size: i32) -> Option<HICON> {
    // SAFETY: recurso del propio módulo; `LoadImageW` crea una copia propia (sin LR_SHARED) que
    // se destruye con `DestroyIcon`.
    let icon = unsafe {
        LoadImageW(
            GetModuleHandleW(null()),
            APP_ICON_ID as usize as *const u16,
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    };
    (!icon.is_null()).then_some(icon as HICON)
}

impl Tray {
    /// Iconos de la ventana, la barra de tareas y la bandeja: el icono personalizado incrustado
    /// en el ejecutable. Si faltase (no debería), se dibuja la «K» original como respaldo.
    pub fn new(accent: u32, background: u32) -> Tray {
        // SAFETY: consulta de métricas del sistema.
        let (small, big) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CXICON)) };
        let (small, big) = (small.max(16), big.max(32));
        Tray {
            small: app_icon(small).unwrap_or_else(|| create_icon(small, accent, background)),
            big: app_icon(big).unwrap_or_else(|| create_icon(big, accent, background)),
            added: false,
        }
    }

    pub fn set_window_icons(&self, hwnd: HWND) {
        // SAFETY: ventana válida; los iconos viven mientras exista Tray (hasta después de la ventana).
        unsafe {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, self.small as isize);
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, self.big as isize);
        }
    }

    fn data(&self, hwnd: HWND) -> NOTIFYICONDATAW {
        // SAFETY: NOTIFYICONDATAW es POD; todos los campos usados se rellenan a continuación.
        let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ID;
        nid
    }

    /// Añade el icono. También se llama cuando el Explorador se reinicia (mensaje TaskbarCreated).
    /// `preset`: nombre del preset activo, mostrado en la información sobre herramientas.
    pub fn add(&mut self, hwnd: HWND, callback_message: u32, preset: &str) {
        let mut nid = self.data(hwnd);
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = callback_message;
        nid.hIcon = self.small;
        Self::fill_tip(&mut nid, preset);
        // SAFETY: estructura válida e inicializada.
        self.added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } != 0;
    }

    /// Actualiza el texto del icono al cambiar de preset.
    pub fn set_preset(&mut self, hwnd: HWND, preset: &str) {
        if self.added {
            let mut nid = self.data(hwnd);
            nid.uFlags = NIF_TIP;
            Self::fill_tip(&mut nid, preset);
            // SAFETY: estructura válida que identifica el icono añadido.
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        }
    }

    fn fill_tip(nid: &mut NOTIFYICONDATAW, preset: &str) {
        let tip = wide(&crate::i18n::trf(crate::i18n::T::TrayTip, &[&preset]));
        let n = tip.len().min(nid.szTip.len() - 1);
        nid.szTip[..n].copy_from_slice(&tip[..n]);
        nid.szTip[n] = 0;
    }

    pub fn remove(&mut self, hwnd: HWND) {
        if self.added {
            let nid = self.data(hwnd);
            // SAFETY: estructura válida que identifica el icono añadido.
            unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
            self.added = false;
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        for icon in [self.small, self.big] {
            if !icon.is_null() {
                // SAFETY: iconos creados con CreateIconIndirect, destruidos una sola vez.
                unsafe { DestroyIcon(icon) };
            }
        }
    }
}

/// Dibuja una «K» del color de acento sobre el color de fondo (respaldo:
/// solo se usa si no se puede cargar el icono incrustado).
fn create_icon(size: i32, accent: u32, background: u32) -> HICON {
    use super::render::colorref;
    // SAFETY: objetos GDI temporales creados y liberados en este bloque; CreateIconIndirect copia
    // los mapas de bits, por lo que pueden eliminarse después.
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let color = CreateCompatibleBitmap(screen, size, size);
        // Máscara a cero = icono completamente opaco.
        let row_bytes = ((size + 15) / 16 * 2) as usize;
        let mask_bits = vec![0u8; row_bytes * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr().cast());
        let old = SelectObject(dc, color);

        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, colorref(background));
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: size,
            bottom: size,
        };
        FillRect(dc, &rect, brush as HBRUSH);
        let face = wide("Segoe UI");
        let font = CreateFontW(
            -(size as f32 * 0.95) as i32,
            0,
            0,
            0,
            FW_BLACK as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            0,
            face.as_ptr(),
        );
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colorref(accent));
        let k = [u16::from(b'K')];
        DrawTextW(
            dc,
            k.as_ptr(),
            1,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        SelectObject(dc, old_font);
        DeleteObject(font);
        SelectObject(dc, old);

        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        DeleteObject(color);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        icon
    }
}
