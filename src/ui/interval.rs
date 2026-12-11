//! Diálogo «Intervalo de autoguardado»: campo numérico + selector de unidad (ms, s, min).
//!
//! Valida en el momento de aceptar: el valor se convierte a milisegundos (unidad interna única) y
//! debe estar entre 1 ms y 59 min 59 s 999 ms (3 599 999 ms). Un valor inválido no se acepta:
//! se explica el motivo y el diálogo sigue abierto.

use crate::config::{format_interval, interval_to_ms, IntervalUnit, MAX_AUTOSAVE_INTERVAL_MS};
use crate::i18n::{tr, trf, T};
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

const CLASS_NAME: &str = "KPSCounterIntervalDialog";
const ID_VALUE: i32 = 10;
const ID_UNIT: i32 = 11;
const ID_ERROR: i32 = 12;
const IDOK_: i32 = 1; // IDOK
const IDCANCEL_: i32 = 2; // IDCANCEL

struct State {
    value: HWND,
    unit: HWND,
    error: HWND,
    result: Option<(u32, IntervalUnit)>,
    done: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Valor inicial del campo: en la unidad preferida si el intervalo es múltiplo exacto; si no, en
/// milisegundos (nunca se redondea).
fn initial(ms: u32, unit: IntervalUnit) -> (u64, IntervalUnit) {
    if u64::from(ms) % unit.millis() == 0 {
        (u64::from(ms) / unit.millis(), unit)
    } else {
        (u64::from(ms), IntervalUnit::Ms)
    }
}

/// Analiza el texto del campo (solo dígitos; sin signo, así que los negativos no son posibles).
pub fn parse_value(text: &str) -> Result<u64, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err(tr(T::IntervalEnterNumber).to_owned());
    }
    if !t.bytes().all(|b| b.is_ascii_digit()) {
        return Err(tr(T::IntervalOnlyDigits).to_owned());
    }
    t.parse::<u64>()
        .map_err(|_| trf(T::IntervalTooBig, &[&MAX_AUTOSAVE_INTERVAL_MS]))
}

fn get_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: búfer local con su tamaño.
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn set_text(hwnd: HWND, text: &str) {
    let w = wide(text);
    // SAFETY: cadena terminada en NUL.
    unsafe { SetWindowTextW(hwnd, w.as_ptr()) };
}

/// Muestra el diálogo (modal respecto a `owner`). Devuelve el intervalo en ms y la unidad elegida,
/// o `None` si se canceló.
pub fn ask(owner: HWND, current_ms: u32, unit: IntervalUnit) -> Option<(u32, IntervalUnit)> {
    let class = wide(CLASS_NAME);
    let title = wide(&format!("{APP_NAME} — {}", tr(T::IntervalTitle)));
    let (value, unit) = initial(current_ms, unit);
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
        let (w, h) = (s(380), s(190));
        let mut r: RECT = zeroed();
        if owner.is_null() || GetWindowRect(owner, &mut r) == 0 {
            r = RECT {
                left: 200,
                top: 200,
                right: 200,
                bottom: 200,
            };
        }
        let x = (r.left + r.right) / 2 - w / 2;
        let y = (r.top + r.bottom) / 2 - h / 2;
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME | WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            x.max(0),
            y.max(0),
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
        let child = |cls: &str,
                     text: &str,
                     style: u32,
                     ex: u32,
                     x: i32,
                     y: i32,
                     cw: i32,
                     ch: i32,
                     id: i32| {
            let (c, t) = (wide(cls), wide(text));
            let hw = CreateWindowExW(
                ex,
                c.as_ptr(),
                t.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                s(x),
                s(y),
                s(cw),
                s(ch),
                hwnd,
                id as usize as HMENU,
                hinstance,
                null(),
            );
            SendMessageW(hw, WM_SETFONT, font as usize, 1);
            hw
        };
        child("STATIC", tr(T::IntervalLabel), 0, 0, 14, 12, 340, 18, -1);
        let value_edit = child(
            "EDIT",
            &value.to_string(),
            WS_TABSTOP | WS_BORDER | ES_NUMBER as u32 | ES_AUTOHSCROLL as u32,
            WS_EX_CLIENTEDGE,
            14,
            34,
            150,
            24,
            ID_VALUE,
        );
        let unit_combo = child(
            "COMBOBOX",
            "",
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            0,
            174,
            34,
            110,
            120,
            ID_UNIT,
        );
        for (i, u) in IntervalUnit::ALL.iter().enumerate() {
            let label = wide(tr(match u {
                IntervalUnit::Ms => T::UnitMs,
                IntervalUnit::S => T::UnitS,
                IntervalUnit::Min => T::UnitMin,
            }));
            SendMessageW(unit_combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
            if *u == unit {
                SendMessageW(unit_combo, CB_SETCURSEL, i, 0);
            }
        }
        child(
            "STATIC",
            &trf(
                T::IntervalRange,
                &[
                    &format_interval(MAX_AUTOSAVE_INTERVAL_MS),
                    &MAX_AUTOSAVE_INTERVAL_MS,
                ],
            ),
            0,
            0,
            14,
            66,
            350,
            18,
            -1,
        );
        let error = child("STATIC", "", 0, 0, 14, 88, 350, 32, ID_ERROR);
        child(
            "BUTTON",
            tr(T::Ok),
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            0,
            176,
            122,
            90,
            28,
            IDOK_,
        );
        child(
            "BUTTON",
            tr(T::Cancel),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            0,
            272,
            122,
            90,
            28,
            IDCANCEL_,
        );
        STATE.with(|st| {
            *st.borrow_mut() = Some(State {
                value: value_edit,
                unit: unit_combo,
                error,
                result: None,
                done: false,
            })
        });
        if !owner.is_null() {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        SetFocus(value_edit);
        SendMessageW(value_edit, EM_SETSEL, 0, -1);
        let mut msg: MSG = zeroed();
        loop {
            let done = STATE.with(|st| st.borrow().as_ref().map_or(true, |s| s.done));
            if done {
                break;
            }
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 || r == -1 {
                if r == 0 {
                    PostQuitMessage(msg.wParam as i32); // se devuelve el WM_QUIT al bucle principal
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

fn accept() {
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        let Some(s) = st.as_mut() else { return };
        // SAFETY: consulta de la selección del cuadro combinado propio.
        let sel = unsafe { SendMessageW(s.unit, CB_GETCURSEL, 0, 0) };
        let unit = IntervalUnit::ALL
            .get(usize::try_from(sel).unwrap_or(1))
            .copied()
            .unwrap_or(IntervalUnit::S);
        let result = parse_value(&get_text(s.value)).and_then(|v| interval_to_ms(v, unit));
        match result {
            Ok(ms) => {
                s.result = Some((ms, unit));
                s.done = true;
            }
            Err(e) => {
                set_text(s.error, &e);
                // SAFETY: foco al campo propio para corregir el valor.
                unsafe { SetFocus(s.value) };
            }
        }
    });
}

fn cancel() {
    STATE.with(|st| {
        if let Some(s) = st.borrow_mut().as_mut() {
            s.done = true;
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match (wparam & 0xFFFF) as i32 {
                IDOK_ => accept(),
                IDCANCEL_ => cancel(),
                _ => {}
            }
            0
        }
        // Botón predeterminado para IsDialogMessageW (Intro = Aceptar).
        DM_GETDEFID => ((DC_HASDEFID as isize) << 16) | IDOK_ as isize,
        WM_CLOSE => {
            cancel();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_parsing_rejects_invalid_text() {
        assert_eq!(parse_value(" 250 "), Ok(250));
        assert!(parse_value("").is_err());
        assert!(parse_value("-5").is_err());
        assert!(parse_value("1.5").is_err());
        assert!(parse_value("99999999999999999999999").is_err());
    }

    #[test]
    fn initial_value_never_rounds() {
        assert_eq!(initial(30_000, IntervalUnit::S), (30, IntervalUnit::S));
        assert_eq!(initial(1_500, IntervalUnit::S), (1_500, IntervalUnit::Ms));
        assert_eq!(initial(120_000, IntervalUnit::Min), (2, IntervalUnit::Min));
    }
}
