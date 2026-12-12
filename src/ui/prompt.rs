//! Diálogo de una línea de texto (nombre de una pestaña nueva o renombrada).
//!
//! Mismo patrón que `interval`: ventana modal con controles nativos y bucle propio con
//! `IsDialogMessageW` (Intro = Aceptar, Esc = Cancelar). Un nombre vacío no se acepta.

use crate::i18n::{tr, T};
use crate::tabs::MAX_TAB_NAME;
use crate::win::{wide, APP_NAME};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetStockObject, COLOR_BTNFACE, DEFAULT_GUI_FONT, HBRUSH};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETSEL;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: &str = "KPSCounterTextDialog";
const ID_TEXT: i32 = 10;
const ID_ERROR: i32 = 12;
const IDOK_: i32 = 1;
const IDCANCEL_: i32 = 2;
const EM_LIMITTEXT_: u32 = 0x00C5;

/// Comprobación del texto antes de aceptarlo (`Err` = mensaje que se muestra).
type Validator = Box<dyn Fn(&str) -> Result<(), String>>;

struct State {
    text: HWND,
    error: HWND,
    result: Option<String>,
    done: bool,
    validate: Validator,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn get_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: búfer local con su tamaño.
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Pide un texto (modal respecto a `owner`). `None` si se canceló.
pub fn ask(owner: HWND, title: &str, label: &str, initial: &str) -> Option<String> {
    ask_with(
        owner,
        title,
        label,
        initial,
        MAX_TAB_NAME,
        Box::new(|_| Ok(())),
    )
}

/// Como [`ask`], con longitud máxima y una comprobación propia (p. ej. un número en un rango).
pub fn ask_with(
    owner: HWND,
    title: &str,
    label: &str,
    initial: &str,
    limit: usize,
    validate: Validator,
) -> Option<String> {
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
            return None;
        }
        let dpi = if owner.is_null() {
            96
        } else {
            GetDpiForWindow(owner).max(96)
        };
        let s = |v: i32| v * dpi as i32 / 96;
        let (w, h) = (s(360), s(170));
        let mut r: RECT = zeroed();
        if owner.is_null() || GetWindowRect(owner, &mut r) == 0 {
            r = RECT {
                left: 200,
                top: 200,
                right: 200,
                bottom: 200,
            };
        }
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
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
            return None;
        }
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let child =
            |cls: &str, text: &str, style: u32, ex: u32, rect: (i32, i32, i32, i32), id: i32| {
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
                    id as usize as HMENU,
                    hinstance,
                    null(),
                );
                SendMessageW(hw, WM_SETFONT, font as usize, 1);
                hw
            };
        child("STATIC", label, 0, 0, (14, 12, 320, 18), -1);
        let text = child(
            "EDIT",
            initial,
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            WS_EX_CLIENTEDGE,
            (14, 34, 316, 24),
            ID_TEXT,
        );
        SendMessageW(text, EM_LIMITTEXT_, limit, 0);
        let error = child("STATIC", "", 0, 0, (14, 64, 320, 18), ID_ERROR);
        child(
            "BUTTON",
            tr(T::Ok),
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            0,
            (146, 94, 90, 28),
            IDOK_,
        );
        child(
            "BUTTON",
            tr(T::Cancel),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            (242, 94, 90, 28),
            IDCANCEL_,
        );
        STATE.with(|st| {
            *st.borrow_mut() = Some(State {
                text,
                error,
                result: None,
                done: false,
                validate,
            })
        });
        if !owner.is_null() {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(text);
        SendMessageW(text, EM_SETSEL, 0, -1);
        let mut msg: MSG = zeroed();
        loop {
            if STATE.with(|st| st.borrow().as_ref().map_or(true, |s| s.done)) {
                break;
            }
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 || r == -1 {
                if r == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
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
        STATE
            .with(|st| st.borrow_mut().take())
            .and_then(|s| s.result)
    }
}

fn finish(accept: bool) {
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        let Some(s) = st.as_mut() else { return };
        if !accept {
            s.done = true;
            return;
        }
        let text = get_text(s.text).trim().to_owned();
        let problem = if text.is_empty() {
            Some(tr(T::NameEmpty).to_owned())
        } else {
            (s.validate)(&text).err()
        };
        if let Some(problem) = problem {
            let msg = wide(&problem);
            // SAFETY: control propio; cadena terminada en NUL.
            unsafe {
                SetWindowTextW(s.error, msg.as_ptr());
                SetFocus(s.text);
            }
            return;
        }
        s.result = Some(text);
        s.done = true;
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match (wparam & 0xFFFF) as i32 {
                IDOK_ => finish(true),
                IDCANCEL_ => finish(false),
                _ => {}
            }
            0
        }
        DM_GETDEFID => ((DC_HASDEFID as isize) << 16) | IDOK_ as isize,
        WM_CLOSE => {
            finish(false);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
