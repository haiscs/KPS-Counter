//! Formulario modal genérico: una lista a la izquierda y controles a la derecha.
//!
//! Lo usan los diálogos de la 2.0.0 que editan una lista (mano de cada tecla, imagen de cada
//! tecla, niveles del mapa de calor). Mismo patrón que el resto de diálogos: ventana modal con
//! controles nativos y bucle propio con `IsDialogMessageW` (Esc o «Cerrar» la cierran). Los cambios
//! se aplican al momento desde el manejador.

use crate::win::{wide, APP_NAME};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, InvalidateRect, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, COLOR_BTNFACE, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL,
    FW_SEMIBOLD, HBRUSH, HFONT, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: &str = "KPSCounterForm";
const ID_CLOSE: usize = 2;
const LIST_ID: usize = 100;
const LBS_NOTIFY_: u32 = 0x0001;
const LBN_SELCHANGE_: u32 = 1;
const LB_ADDSTRING_: u32 = 0x0180;
const LB_RESETCONTENT_: u32 = 0x0184;
const LB_SETCURSEL_: u32 = 0x0186;
const LB_GETCURSEL_: u32 = 0x0188;
const EN_CHANGE_: u32 = 0x0300;
const CBN_SELCHANGE_: u32 = 1;

/// Tipo de control de un formulario.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Label,
    Bold,
    Button,
    Edit,
    /// Campo numérico (solo dígitos).
    Number,
    /// Muestra de color (se pinta con [`Ctx::set_color`]).
    Swatch,
    Combo,
}

/// Evento que recibe el manejador.
pub enum Event {
    Init,
    /// Cambió la fila seleccionada de la lista (`None`: ninguna).
    Select(Option<usize>),
    /// Botón o casilla pulsados (id del control).
    Click(usize),
    /// Texto de un campo cambiado (id del control).
    Change(usize),
    /// Elemento elegido en una lista desplegable (id, índice).
    Pick(usize, usize),
}

/// Descripción de un control: tipo, texto, posición (x, y, ancho, alto a 96 ppp) e id (>= 1000).
pub struct Spec {
    pub kind: Kind,
    pub text: String,
    pub rect: (i32, i32, i32, i32),
    pub id: usize,
}

pub fn spec(kind: Kind, text: &str, rect: (i32, i32, i32, i32), id: usize) -> Spec {
    Spec {
        kind,
        text: text.to_owned(),
        rect,
        id,
    }
}

struct State {
    hwnd: HWND,
    list: HWND,
    controls: Vec<(usize, HWND, Kind)>,
    brushes: Vec<(usize, HBRUSH)>,
    syncing: bool,
    done: bool,
}

/// Manejador de los eventos del formulario.
type Handler = Box<dyn FnMut(&mut Ctx, Event)>;

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

/// Acceso a los controles desde el manejador.
pub struct Ctx {
    pub hwnd: HWND,
    list: HWND,
    controls: Vec<(usize, HWND, Kind)>,
}

impl Ctx {
    fn control(&self, id: usize) -> HWND {
        self.controls
            .iter()
            .find(|(i, _, _)| *i == id)
            .map_or(null_mut(), |&(_, h, _)| h)
    }

    /// Sustituye las filas de la lista conservando la selección (si sigue existiendo).
    pub fn set_list(&mut self, items: &[String]) {
        let current = self.selected();
        syncing(|| {
            // SAFETY: lista propia; cadenas terminadas en NUL vivas durante cada llamada.
            unsafe {
                SendMessageW(self.list, LB_RESETCONTENT_, 0, 0);
                for item in items {
                    let w = wide(item);
                    SendMessageW(self.list, LB_ADDSTRING_, 0, w.as_ptr() as LPARAM);
                }
            }
        });
        if let Some(i) = current.filter(|&i| i < items.len()) {
            self.select(Some(i));
        }
    }

    pub fn selected(&self) -> Option<usize> {
        // SAFETY: lista propia.
        let i = unsafe { SendMessageW(self.list, LB_GETCURSEL_, 0, 0) };
        usize::try_from(i).ok()
    }

    pub fn select(&mut self, i: Option<usize>) {
        syncing(|| {
            // SAFETY: lista propia.
            unsafe { SendMessageW(self.list, LB_SETCURSEL_, i.unwrap_or(usize::MAX), 0) };
        });
    }

    pub fn set_text(&mut self, id: usize, text: &str) {
        let h = self.control(id);
        if get_text(h) == text {
            return;
        }
        let w = wide(text);
        syncing(|| {
            // SAFETY: control propio; cadena terminada en NUL.
            unsafe { SetWindowTextW(h, w.as_ptr()) };
        });
    }

    pub fn text(&self, id: usize) -> String {
        get_text(self.control(id))
    }

    pub fn enable(&mut self, id: usize, on: bool) {
        // SAFETY: control propio.
        unsafe { EnableWindow(self.control(id), i32::from(on)) };
    }

    /// Longitud máxima de un campo de texto.
    pub fn limit(&mut self, id: usize, chars: usize) {
        // SAFETY: control propio (EM_LIMITTEXT).
        unsafe { SendMessageW(self.control(id), 0x00C5, chars, 0) };
    }

    pub fn fill_combo(&mut self, id: usize, items: &[String], selected: usize) {
        let h = self.control(id);
        syncing(|| {
            // SAFETY: lista desplegable propia; cadenas vivas durante cada llamada.
            unsafe {
                SendMessageW(h, CB_RESETCONTENT, 0, 0);
                for item in items {
                    let w = wide(item);
                    SendMessageW(h, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
                }
                SendMessageW(h, CB_SETCURSEL, selected, 0);
            }
        });
    }

    /// Color de una muestra.
    pub fn set_color(&mut self, id: usize, rgb: u32) {
        let h = self.control(id);
        STATE.with(|st| {
            if let Some(s) = st.borrow_mut().as_mut() {
                // SAFETY: pincel propio; el anterior se libera tras sustituirlo.
                unsafe {
                    let brush = CreateSolidBrush(super::render::colorref(rgb));
                    match s.brushes.iter_mut().find(|(i, _)| *i == id) {
                        Some((_, b)) => {
                            DeleteObject(*b);
                            *b = brush;
                        }
                        None => s.brushes.push((id, brush)),
                    }
                }
            }
        });
        // SAFETY: control propio.
        unsafe { InvalidateRect(h, null(), 1) };
    }
}

/// Texto de un control.
pub fn get_text(h: HWND) -> String {
    // SAFETY: control propio; búfer local con su tamaño.
    unsafe {
        let n = GetWindowTextLengthW(h).max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..got])
    }
}

fn syncing(f: impl FnOnce()) {
    let prev = STATE.with(|st| {
        st.borrow_mut()
            .as_mut()
            .map(|s| std::mem::replace(&mut s.syncing, true))
    });
    f();
    STATE.with(|st| {
        if let (Some(s), Some(p)) = (st.borrow_mut().as_mut(), prev) {
            s.syncing = p;
        }
    });
}

fn ctx() -> Option<Ctx> {
    STATE.with(|st| {
        st.borrow().as_ref().map(|s| Ctx {
            hwnd: s.hwnd,
            list: s.list,
            controls: s.controls.clone(),
        })
    })
}

fn emit(event: Event) {
    let Some(mut c) = ctx() else { return };
    let handler = HANDLER.with(|h| h.borrow_mut().take());
    if let Some(mut handler) = handler {
        handler(&mut c, event);
        HANDLER.with(|h| *h.borrow_mut() = Some(handler));
    }
}

/// Muestra el formulario (modal respecto a `owner`). `size` a 96 ppp; la lista ocupa
/// `list_rect`. El botón «Cerrar» se añade abajo a la derecha.
pub fn run(
    owner: HWND,
    title: &str,
    size: (i32, i32),
    list_rect: (i32, i32, i32, i32),
    specs: Vec<Spec>,
    handler: impl FnMut(&mut Ctx, Event) + 'static,
) {
    if STATE.with(|st| st.borrow().is_some()) {
        return; // ya hay un formulario abierto
    }
    let class = wide(CLASS_NAME);
    let title = wide(&format!("{APP_NAME} — {title}"));
    // SAFETY: registro de clase, creación de ventanas y bucle de mensajes con estructuras y
    // cadenas válidas durante las llamadas. Todo ocurre en el hilo de la interfaz.
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
            lpszClassName: class.as_ptr(),
            hIcon: super::tray::app_icon(32).unwrap_or(null_mut()),
            ..zeroed()
        };
        if RegisterClassExW(&wc) == 0 && GetLastError() != 1410 {
            return;
        }
        let dpi = if owner.is_null() {
            96
        } else {
            GetDpiForWindow(owner).max(96) as i32
        };
        let s = |v: i32| v * dpi / 96;
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: s(size.0),
            bottom: s(size.1),
        };
        AdjustWindowRectEx(&mut wr, style, 0, WS_EX_DLGMODALFRAME);
        let (w, h) = (wr.right - wr.left, wr.bottom - wr.top);
        let mut r: RECT = zeroed();
        if owner.is_null() || GetWindowRect(owner, &mut r) == 0 {
            r = RECT {
                left: GetSystemMetrics(SM_CXSCREEN) / 2,
                top: GetSystemMetrics(SM_CYSCREEN) / 2,
                right: GetSystemMetrics(SM_CXSCREEN) / 2,
                bottom: GetSystemMetrics(SM_CYSCREEN) / 2,
            };
        }
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            title.as_ptr(),
            style,
            ((r.left + r.right) / 2 - w / 2).max(0),
            ((r.top + r.bottom) / 2 - h / 2).max(0),
            w,
            h,
            owner,
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let face = wide("Segoe UI");
        let font = |weight: u32| -> HFONT {
            CreateFontW(
                -s(12),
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
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH as u32) | (FF_DONTCARE as u32),
                face.as_ptr(),
            )
        };
        let (body, bold) = (font(FW_NORMAL), font(FW_SEMIBOLD));
        let make = |cls: &str,
                    text: &str,
                    style: u32,
                    ex: u32,
                    rect: (i32, i32, i32, i32),
                    id: usize,
                    f: HFONT| {
            let (c, t) = (wide(cls), wide(text));
            let hw = CreateWindowExW(
                ex,
                c.as_ptr(),
                t.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                s(rect.0),
                s(rect.1),
                s(rect.2),
                s(rect.3),
                hwnd,
                id as HMENU,
                hinstance,
                null(),
            );
            SendMessageW(hw, WM_SETFONT, f as usize, 1);
            hw
        };
        let list = make(
            "LISTBOX",
            "",
            WS_TABSTOP | WS_VSCROLL | WS_BORDER | LBS_NOTIFY_,
            0,
            list_rect,
            LIST_ID,
            body,
        );
        let mut controls = Vec::new();
        for sp in specs {
            let (cls, style, ex, f) = match sp.kind {
                Kind::Label => ("STATIC", 0, 0, body),
                Kind::Bold => ("STATIC", 0, 0, bold),
                Kind::Button => ("BUTTON", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, body),
                Kind::Edit => (
                    "EDIT",
                    WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
                    0,
                    body,
                ),
                Kind::Number => (
                    "EDIT",
                    WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32 | ES_NUMBER as u32,
                    0,
                    body,
                ),
                Kind::Swatch => ("STATIC", WS_BORDER, 0, body),
                Kind::Combo => (
                    "COMBOBOX",
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                    0,
                    body,
                ),
            };
            let hw = make(cls, &sp.text, style, ex, sp.rect, sp.id, f);
            controls.push((sp.id, hw, sp.kind));
        }
        make(
            "BUTTON",
            crate::i18n::tr(crate::i18n::T::SetClose),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            (size.0 - 12 - 96, size.1 - 38, 96, 28),
            ID_CLOSE,
            body,
        );
        STATE.with(|st| {
            *st.borrow_mut() = Some(State {
                hwnd,
                list,
                controls,
                brushes: Vec::new(),
                syncing: false,
                done: false,
            })
        });
        HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(handler)));
        emit(Event::Init);
        if !owner.is_null() {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        let mut msg: MSG = zeroed();
        while !STATE.with(|st| st.borrow().as_ref().map_or(true, |s| s.done)) {
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if r == -1 {
                break;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !owner.is_null() {
            EnableWindow(owner, 1);
        }
        DestroyWindow(hwnd);
        if !owner.is_null() {
            SetForegroundWindow(owner);
        }
        HANDLER.with(|h| h.borrow_mut().take());
        if let Some(state) = STATE.with(|st| st.borrow_mut().take()) {
            for (_, b) in state.brushes {
                DeleteObject(b);
            }
        }
        DeleteObject(body);
        DeleteObject(bold);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let (id, code) = (wparam & 0xFFFF, ((wparam >> 16) & 0xFFFF) as u32);
            if id == ID_CLOSE || (id == 2 && lparam == 0) {
                STATE.with(|st| {
                    if let Some(s) = st.borrow_mut().as_mut() {
                        s.done = true;
                    }
                });
                return 0;
            }
            let syncing = STATE.with(|st| st.borrow().as_ref().map_or(true, |s| s.syncing));
            if syncing || lparam == 0 {
                return 0;
            }
            let kind = STATE.with(|st| {
                st.borrow()
                    .as_ref()
                    .and_then(|s| s.controls.iter().find(|(i, _, _)| *i == id).map(|c| c.2))
            });
            if id == LIST_ID && code == LBN_SELCHANGE_ {
                let sel = SendMessageW(lparam as HWND, LB_GETCURSEL_, 0, 0);
                emit(Event::Select(usize::try_from(sel).ok()));
            } else if let Some(kind) = kind {
                match (kind, code) {
                    (Kind::Button, 0) => emit(Event::Click(id)),
                    (Kind::Edit | Kind::Number, EN_CHANGE_) => emit(Event::Change(id)),
                    (Kind::Combo, CBN_SELCHANGE_) => {
                        let sel = SendMessageW(lparam as HWND, CB_GETCURSEL, 0, 0);
                        if let Ok(i) = usize::try_from(sel) {
                            emit(Event::Pick(id, i));
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let brush = STATE.with(|st| {
                st.borrow().as_ref().and_then(|s| {
                    let id = s
                        .controls
                        .iter()
                        .find(|(_, h, k)| *h == lparam as HWND && *k == Kind::Swatch)?
                        .0;
                    s.brushes.iter().find(|(i, _)| *i == id).map(|b| b.1)
                })
            });
            match brush {
                Some(b) => b as LRESULT,
                None => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
        WM_CLOSE => {
            STATE.with(|st| {
                if let Some(s) = st.borrow_mut().as_mut() {
                    s.done = true;
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
