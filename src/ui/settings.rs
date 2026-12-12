//! Ventana «Open Settings»: todas las preferencias en un solo sitio.
//!
//! Tres páginas, elegidas con los botones de arriba:
//! - **Este perfil**: opciones de la ventana, estadísticas, decimales, autoguardado y atajo. Se
//!   guardan en el preset abierto.
//! - **Colores**: cada color del perfil en RGB (tres campos 0–255) y en HEX (`#RRGGBB`); al
//!   escribir en uno se actualiza el otro y el overlay, al momento.
//! - **General**: idioma, inicio con Windows, botones de la ventana y actualizaciones. Se guardan
//!   en `settings.json` (comunes a todos los perfiles e instancias).
//!
//! Los cambios se aplican en cuanto se hacen (no hay «Aceptar»): cada control llama a la misma
//! lógica que usaban los menús y después se vuelven a leer todos los valores, de modo que la
//! ventana siempre muestra el estado real. Mismo patrón que el resto de diálogos: bucle de
//! mensajes propio y ventana propietaria deshabilitada mientras está abierta.

use super::*;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    COLOR_BTNFACE, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBRUSH,
    HFONT, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;

#[path = "settings_fx.rs"]
mod fx;

const CLASS_NAME: &str = "KPSCounterSettings";
/// Número de páginas (ver `PAGE_ORDER`).
const PAGES: usize = 5;
/// Orden de los botones de página: Este perfil, Funciones, Extras, Colores, General.
const PAGE_ORDER: [usize; PAGES] = [0, fx::PAGE_FEATURES, fx::PAGE_EXTRAS, 1, 2];
/// Tamaño del área de cliente a 96 ppp (el mismo que el selector de perfiles).
const WIDTH: i32 = 520;
const HEIGHT: i32 = 452;
/// Refresco de las frecuencias medidas del KPS con decimales (página «Este perfil»).
const TIMER_INFO: usize = 1;
const IDCLOSE_: usize = 2; // IDCANCEL: Esc y el botón Cerrar

// Estilos y notificaciones de los controles estándar (winuser.h).
const STYLE_CHECKBOX: u32 = 0x0002; // BS_CHECKBOX (el estado lo pone `refresh`)
const STYLE_RADIO: u32 = 0x0004; // BS_RADIOBUTTON
const STYLE_PUSHLIKE: u32 = 0x1000; // BS_PUSHLIKE
const STYLE_PUSH: u32 = 0x0000; // BS_PUSHBUTTON
const STYLE_ETCHED_HORZ: u32 = 0x0010; // SS_ETCHEDHORZ
const STYLE_DROPDOWNLIST: u32 = 0x0003; // CBS_DROPDOWNLIST
const STYLE_EDIT_NUMBER: u32 = 0x2000; // ES_NUMBER
const STYLE_EDIT_AUTOHSCROLL: u32 = 0x0080; // ES_AUTOHSCROLL
const NOTE_CLICKED: u32 = 0; // BN_CLICKED
const NOTE_SELCHANGE: u32 = 1; // CBN_SELCHANGE
const NOTE_CHANGE: u32 = 0x0300; // EN_CHANGE
const NOTE_KILLFOCUS: u32 = 0x0200; // EN_KILLFOCUS
const MSG_SETCHECK: u32 = 0x00F1; // BM_SETCHECK
const MSG_SETLIMITTEXT: u32 = 0x00C5; // EM_LIMITTEXT

/// Qué hacer al cerrar la ventana.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum After {
    Nothing,
    /// «Cambiar…» el atajo: la asignación se hace en la ventana principal (pulsando el atajo).
    BindHotkey,
    /// «Cambiar…» el atajo para reiniciar la sesión.
    BindResetHotkey,
    /// El idioma cambió: se vuelve a abrir la ventana (en la misma página) con los textos nuevos.
    Reopen(usize),
}

/// Colores editables del perfil, en el orden de la página «Colores».
const COLOR_CMDS: [u32; 3] = [CMD_BG_COLOR, CMD_TEXT_COLOR, CMD_ACCENT_COLOR];

fn default_color(k: usize) -> u32 {
    let d = Config::default();
    [d.background_color, d.text_color, d.accent_color][k]
}

/// Controles (identificados por su ventana: `WM_COMMAND` trae el control en `lparam`).
#[derive(Clone, Copy)]
struct Ctl {
    hwnd: HWND,
    owner: HWND,
    tabs: [HWND; PAGES],
    profile_note: HWND,
    colors_note: HWND,
    general_note: HWND,
    compact: HWND,
    borderless: HWND,
    topmost: HWND,
    transparent: HWND,
    click_through: HWND,
    opacity: HWND,
    scope: HWND,
    show: HWND,
    decimals_on: HWND,
    decimals: HWND,
    precision: HWND,
    autosave: HWND,
    interval: HWND,
    hotkey: HWND,
    hotkey_change: HWND,
    reset: HWND,
    swatch: [HWND; 3],
    r: [HWND; 3],
    g: [HWND; 3],
    b: [HWND; 3],
    hex: [HWND; 3],
    default: [HWND; 3],
    language: HWND,
    autostart: HWND,
    always_hide: HWND,
    minimize: HWND,
    close: HWND,
    updates: HWND,
    fx: fx::FxCtl,
}

struct State {
    ctl: Ctl,
    /// Cada control con la página a la que pertenece (los que no están aquí se ven siempre).
    pages: Vec<(HWND, usize)>,
    page: usize,
    /// Pinceles de las muestras de color y el color que pinta cada uno.
    brushes: [(HBRUSH, u32); 3],
    fonts: [HFONT; 2],
    /// Valores de la lista de opacidad (los pasos del menú y, si no es uno de ellos, el actual).
    opacity_items: Vec<u8>,
    precision_text: String,
    done: bool,
    after: After,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// Ventana abierta (para no abrir dos a la vez desde el menú de la bandeja).
    static OPEN: Cell<HWND> = const { Cell::new(null_mut()) };
    /// Mientras `refresh` rellena los controles, sus notificaciones no son cambios del usuario.
    static SYNCING: Cell<bool> = const { Cell::new(false) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|c| c.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn ctl() -> Option<Ctl> {
    with_state(|s| s.ctl)
}

/// Ejecuta `f` marcando que los cambios de los controles vienen del programa.
fn syncing(f: impl FnOnce()) {
    let previous = SYNCING.with(|s| s.replace(true));
    f();
    SYNCING.with(|s| s.set(previous));
}

fn set_text(h: HWND, text: &str) {
    if window_text(h) == text {
        return; // evita parpadeos y no mueve el cursor de un campo que no cambia
    }
    let w = wide(text);
    // SAFETY: cadena terminada en NUL que vive durante la llamada.
    unsafe { SetWindowTextW(h, w.as_ptr()) };
}

fn window_text(h: HWND) -> String {
    // SAFETY: búfer local del tamaño indicado.
    unsafe {
        let len = GetWindowTextLengthW(h).max(0) as usize;
        let mut buf = vec![0u16; len + 1];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

fn set_check(h: HWND, on: bool) {
    // SAFETY: mensaje estándar a un botón propio.
    unsafe { SendMessageW(h, MSG_SETCHECK, usize::from(on), 0) };
}

fn enable(h: HWND, on: bool) {
    // SAFETY: control propio.
    unsafe { EnableWindow(h, i32::from(on)) };
}

fn combo_fill(h: HWND, items: &[String]) {
    // SAFETY: mensajes estándar a un cuadro combinado propio; cadenas válidas durante la llamada.
    unsafe {
        SendMessageW(h, CB_RESETCONTENT, 0, 0);
        for item in items {
            let w = wide(item);
            SendMessageW(h, CB_ADDSTRING, 0, w.as_ptr() as LPARAM);
        }
    }
}

fn combo_get(h: HWND) -> Option<usize> {
    // SAFETY: consulta de la selección de un cuadro combinado propio.
    usize::try_from(unsafe { SendMessageW(h, CB_GETCURSEL, 0, 0) }).ok()
}

fn combo_set(h: HWND, i: usize) {
    if combo_get(h) != Some(i) {
        // SAFETY: mensaje estándar a un cuadro combinado propio.
        unsafe { SendMessageW(h, CB_SETCURSEL, i, 0) };
    }
}

/// Lista de opacidades: los pasos del menú y, si el perfil tiene otro valor, también ese.
fn opacity_items(current: u8) -> Vec<u8> {
    let mut items = OPACITY_STEPS.to_vec();
    if !items.contains(&current) {
        items.push(current);
        items.sort_unstable_by(|a, b| b.cmp(a));
    }
    items
}

/// Texto de la casilla «Iniciar con Windows» con el estado real del registro.
fn autostart_text(state: &crate::startup::State) -> String {
    use crate::startup::State;
    match state {
        State::DisabledByWindows => format!(
            "{} — {}",
            tr(T::MenuAutostart),
            tr(T::MenuAutostartDisabled)
        ),
        State::On { other_exe: Some(p) } => format!(
            "{} — {}",
            tr(T::MenuAutostart),
            trf(T::MenuAutostartOther, &[&p.display()])
        ),
        _ => tr(T::MenuAutostart).to_owned(),
    }
}

/// Abre la ventana (modal respecto a `owner`, la ventana del contador) y hace lo que pida al
/// cerrarse. Si ya está abierta, solo la trae al frente.
pub(super) fn open(owner: HWND) {
    let existing = OPEN.with(Cell::get);
    if !existing.is_null() {
        // SAFETY: ventana propia todavía abierta.
        unsafe { SetForegroundWindow(existing) };
        return;
    }
    let mut page = 0;
    loop {
        match run(owner, page) {
            After::Nothing => return,
            After::Reopen(p) => page = p,
            After::BindHotkey => {
                let notice = with_app(|app| app.command(CMD_HOTKEY)).flatten();
                notify(owner, notice);
                return;
            }
            After::BindResetHotkey => {
                let notice = with_app(|app| app.command(CMD_RESET_HOTKEY_BIND)).flatten();
                notify(owner, notice);
                return;
            }
        }
    }
}

fn run(owner: HWND, page: usize) -> After {
    let Some(hwnd) = create(owner) else {
        return After::Nothing;
    };
    OPEN.with(|o| o.set(hwnd));
    show_page(page);
    refresh();
    // SAFETY: bucle de mensajes modal del hilo de interfaz (como el selector de perfiles).
    // IsDialogMessageW da la navegación con Tab y Esc. Si llega WM_QUIT se reenvía al bucle
    // principal.
    unsafe {
        if !owner.is_null() {
            EnableWindow(owner, 0);
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        let mut msg: MSG = zeroed();
        while !with_state(|s| s.done).unwrap_or(true) {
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
        KillTimer(hwnd, TIMER_INFO);
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        if !owner.is_null() {
            SetForegroundWindow(owner);
        }
    }
    OPEN.with(|o| o.set(null_mut()));
    let Some(state) = STATE.with(|c| c.borrow_mut().take()) else {
        return After::Nothing;
    };
    // SAFETY: objetos GDI propios; los controles que los usaban ya se destruyeron.
    unsafe {
        for font in state.fonts {
            DeleteObject(font);
        }
        for (brush, _) in state.brushes {
            if !brush.is_null() {
                DeleteObject(brush);
            }
        }
    }
    state.after
}

fn create(owner: HWND) -> Option<HWND> {
    let class = wide(CLASS_NAME);
    let (name, cfg_opacity) = with_app(|app| (app.active.name.clone(), app.config.opacity))?;
    // SAFETY: registro de clase y creación de ventanas con estructuras y cadenas válidas durante
    // las llamadas. Todo ocurre en el hilo de la interfaz.
    unsafe {
        let hinstance = GetModuleHandleW(null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
            lpszClassName: class.as_ptr(),
            hIcon: super::tray::app_icon(GetSystemMetrics(SM_CXICON).max(32)).unwrap_or(null_mut()),
            hIconSm: super::tray::app_icon(GetSystemMetrics(SM_CXSMICON).max(16))
                .unwrap_or(null_mut()),
            ..zeroed()
        };
        if RegisterClassExW(&wc) == 0 && GetLastError() != 1410 {
            return None;
        }
        let dpi = if owner.is_null() {
            GetDpiForSystem()
        } else {
            GetDpiForWindow(owner)
        }
        .max(96) as i32;
        let s = |v: i32| v * dpi / 96;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: s(WIDTH),
            bottom: s(HEIGHT),
        };
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        // Centrada sobre la ventana del contador si se ve; si no, en el centro de la pantalla.
        let mut o: RECT = zeroed();
        let (cx, cy) =
            if !owner.is_null() && IsWindowVisible(owner) != 0 && GetWindowRect(owner, &mut o) != 0
            {
                ((o.left + o.right) / 2, (o.top + o.bottom) / 2)
            } else {
                (
                    GetSystemMetrics(SM_CXSCREEN) / 2,
                    GetSystemMetrics(SM_CYSCREEN) / 2,
                )
            };
        // Siempre entera dentro del área de trabajo del monitor donde cae el centro.
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let around = RECT {
            left: cx,
            top: cy,
            right: cx + 1,
            bottom: cy + 1,
        };
        let work =
            if GetMonitorInfoW(MonitorFromRect(&around, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
                mi.rcWork
            } else {
                RECT {
                    left: 0,
                    top: 0,
                    right: GetSystemMetrics(SM_CXSCREEN),
                    bottom: GetSystemMetrics(SM_CYSCREEN),
                }
            };
        let x = (cx - w / 2).clamp(work.left, (work.right - w).max(work.left));
        let y = (cy - h / 2).clamp(work.top, (work.bottom - h).max(work.top));
        let title = wide(&format!("{} — {}", win::APP_NAME, tr(T::SetTitle)));
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style,
            x,
            y,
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

        let face = wide("Segoe UI");
        let font = |px: i32, weight: u32| {
            CreateFontW(
                -s(px),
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
        let body = font(12, FW_NORMAL);
        let bold = font(12, FW_SEMIBOLD);
        let mut pages: Vec<(HWND, usize)> = Vec::new();
        let mut child = |page: Option<usize>,
                         class: &str,
                         text: &str,
                         style: u32,
                         ex: u32,
                         rect: (i32, i32, i32, i32),
                         id: usize,
                         f: HFONT| {
            let c = wide(class);
            let t = wide(text);
            let h = CreateWindowExW(
                ex,
                c.as_ptr(),
                t.as_ptr(),
                WS_CHILD | style,
                s(rect.0),
                s(rect.1),
                s(rect.2),
                s(rect.3),
                hwnd,
                id as HMENU,
                hinstance,
                null(),
            );
            SendMessageW(h, WM_SETFONT, f as usize, 0);
            match page {
                Some(p) => pages.push((h, p)),
                None => {
                    ShowWindow(h, SW_SHOWNA);
                }
            }
            h
        };
        let tab = WS_TABSTOP;
        let check = STYLE_CHECKBOX | tab;
        let combo = STYLE_DROPDOWNLIST | WS_VSCROLL | tab;
        let push = STYLE_PUSH | tab;
        let mut c: Ctl = zeroed();
        c.hwnd = hwnd;
        c.owner = owner;

        // --- Botones de página y pie (siempre visibles) ---
        let names = [
            T::SetPageProfile,
            T::SetPageColors,
            T::SetPageGeneral,
            T::SetPageFeatures,
            T::SetPageExtras,
        ];
        for (slot, &page) in PAGE_ORDER.iter().enumerate() {
            c.tabs[page] = child(
                None,
                "BUTTON",
                tr(names[page]),
                STYLE_RADIO | STYLE_PUSHLIKE | tab,
                0,
                (12 + 100 * slot as i32, 8, 96, 28),
                0,
                body,
            );
        }
        child(
            None,
            "STATIC",
            "",
            STYLE_ETCHED_HORZ,
            0,
            (12, 44, WIDTH - 24, 2),
            0,
            body,
        );
        child(
            None,
            "BUTTON",
            tr(T::SetClose),
            push,
            0,
            (WIDTH - 12 - 96, HEIGHT - 36, 96, 28),
            IDCLOSE_,
            body,
        );

        // --- Página 0: este perfil ---
        let p = Some(0);
        let col2 = 262;
        c.profile_note = child(p, "STATIC", "", 0, 0, (16, 52, 492, 18), 0, body);
        child(
            p,
            "STATIC",
            tr(T::SetWindow),
            0,
            0,
            (16, 72, 240, 18),
            0,
            bold,
        );
        c.compact = child(
            p,
            "BUTTON",
            tr(T::MenuCompact),
            check,
            0,
            (16, 91, 236, 20),
            0,
            body,
        );
        c.borderless = child(
            p,
            "BUTTON",
            tr(T::MenuBorderless),
            check,
            0,
            (col2, 91, 246, 20),
            0,
            body,
        );
        c.topmost = child(
            p,
            "BUTTON",
            tr(T::MenuTopmost),
            check,
            0,
            (16, 112, 236, 20),
            0,
            body,
        );
        c.transparent = child(
            p,
            "BUTTON",
            tr(T::MenuTransparent),
            check,
            0,
            (col2, 112, 246, 20),
            0,
            body,
        );
        c.click_through = child(
            p,
            "BUTTON",
            tr(T::MenuClickThrough),
            check,
            0,
            (16, 133, 236, 20),
            0,
            body,
        );
        child(
            p,
            "STATIC",
            tr(T::SetOpacity),
            0,
            0,
            (col2, 136, 80, 18),
            0,
            body,
        );
        c.opacity = child(p, "COMBOBOX", "", combo, 0, (346, 132, 90, 240), 0, body);
        combo_fill(
            c.opacity,
            &opacity_items(cfg_opacity)
                .iter()
                .map(|v| format!("{v} %"))
                .collect::<Vec<_>>(),
        );

        child(
            p,
            "STATIC",
            tr(T::SetStatistics),
            0,
            0,
            (16, 160, 240, 18),
            0,
            bold,
        );
        child(
            p,
            "STATIC",
            tr(T::SetScope),
            0,
            0,
            (16, 182, 90, 18),
            0,
            body,
        );
        c.scope = child(p, "COMBOBOX", "", combo, 0, (110, 178, 330, 120), 0, body);
        combo_fill(
            c.scope,
            &[
                tr(T::MenuStatsIndependent).to_owned(),
                tr(T::MenuStatsShared).to_owned(),
            ],
        );
        child(
            p,
            "STATIC",
            tr(T::SetShow),
            0,
            0,
            (16, 209, 90, 18),
            0,
            body,
        );
        c.show = child(p, "COMBOBOX", "", combo, 0, (110, 205, 330, 120), 0, body);
        combo_fill(
            c.show,
            &[
                tr(T::SetShowHistory).to_owned(),
                tr(T::SetShowSession).to_owned(),
            ],
        );
        c.decimals_on = child(
            p,
            "BUTTON",
            tr(T::MenuDecimalsShow),
            check,
            0,
            (16, 234, 236, 20),
            0,
            body,
        );
        child(
            p,
            "STATIC",
            tr(T::SetDecimals),
            0,
            0,
            (col2, 236, 80, 18),
            0,
            body,
        );
        c.decimals = child(p, "COMBOBOX", "", combo, 0, (346, 232, 90, 120), 0, body);
        combo_fill(
            c.decimals,
            &(crate::config::MIN_KPS_DECIMALS..=crate::config::MAX_KPS_DECIMALS)
                .map(|n| format!("{n}  ({:.*})", usize::from(n), 15.3))
                .collect::<Vec<_>>(),
        );
        c.precision = child(p, "STATIC", "", 0, 0, (34, 256, 474, 48), 0, body);

        child(
            p,
            "STATIC",
            tr(T::SetSaving),
            0,
            0,
            (16, 306, 240, 18),
            0,
            bold,
        );
        child(
            p,
            "STATIC",
            tr(T::SetAutosave),
            0,
            0,
            (16, 329, 90, 18),
            0,
            body,
        );
        c.autosave = child(p, "COMBOBOX", "", combo, 0, (110, 325, 220, 120), 0, body);
        combo_fill(
            c.autosave,
            &[
                tr(T::MenuAutosaveOff).to_owned(),
                tr(T::SetAutosaveInterval).to_owned(),
                tr(T::MenuAutosavePerPress).to_owned(),
            ],
        );
        c.interval = child(p, "BUTTON", "", push, 0, (338, 324, 170, 25), 0, body);
        c.hotkey = child(p, "STATIC", "", 0, 0, (16, 357, 318, 18), 0, body);
        c.hotkey_change = child(
            p,
            "BUTTON",
            tr(T::SetHotkeyChange),
            push,
            0,
            (338, 353, 170, 25),
            0,
            body,
        );
        c.reset = child(
            p,
            "BUTTON",
            tr(T::SetResetProfile),
            push,
            0,
            (12, HEIGHT - 36, 280, 28),
            0,
            body,
        );

        // --- Página 1: colores ---
        let p = Some(1);
        c.colors_note = child(p, "STATIC", "", 0, 0, (16, 52, 492, 36), 0, body);
        for (text, x) in [("R", 176), ("G", 226), ("B", 276), ("HEX", 330)] {
            child(p, "STATIC", text, 0, 0, (x + 2, 98, 60, 16), 0, bold);
        }
        let edit = WS_BORDER | STYLE_EDIT_AUTOHSCROLL | tab;
        for (k, label) in [T::SetColorBackground, T::SetColorText, T::SetColorAccent]
            .into_iter()
            .enumerate()
        {
            let y = 118 + 36 * k as i32;
            child(p, "STATIC", tr(label), 0, 0, (16, y + 4, 104, 18), 0, body);
            c.swatch[k] = child(p, "STATIC", "", WS_BORDER, 0, (124, y, 44, 24), 0, body);
            c.r[k] = child(
                p,
                "EDIT",
                "",
                edit | STYLE_EDIT_NUMBER,
                0,
                (176, y, 44, 24),
                0,
                body,
            );
            c.g[k] = child(
                p,
                "EDIT",
                "",
                edit | STYLE_EDIT_NUMBER,
                0,
                (226, y, 44, 24),
                0,
                body,
            );
            c.b[k] = child(
                p,
                "EDIT",
                "",
                edit | STYLE_EDIT_NUMBER,
                0,
                (276, y, 44, 24),
                0,
                body,
            );
            c.hex[k] = child(p, "EDIT", "", edit, 0, (330, y, 84, 24), 0, body);
            for h in [c.r[k], c.g[k], c.b[k]] {
                SendMessageW(h, MSG_SETLIMITTEXT, 3, 0);
            }
            SendMessageW(c.hex[k], MSG_SETLIMITTEXT, 7, 0);
            c.default[k] = child(
                p,
                "BUTTON",
                tr(T::SetColorDefault),
                push,
                0,
                (422, y, 86, 24),
                0,
                body,
            );
        }

        // --- Página 2: general ---
        let p = Some(2);
        c.general_note = child(p, "STATIC", "", 0, 0, (16, 52, 492, 36), 0, body);
        child(
            p,
            "STATIC",
            tr(T::SetLanguage),
            0,
            0,
            (16, 99, 150, 18),
            0,
            body,
        );
        c.language = child(p, "COMBOBOX", "", combo, 0, (176, 95, 200, 120), 0, body);
        combo_fill(
            c.language,
            &crate::i18n::Lang::ALL
                .iter()
                .map(|l| l.native_name().to_owned())
                .collect::<Vec<_>>(),
        );
        c.autostart = child(p, "BUTTON", "", check, 0, (16, 130, 492, 20), 0, body);
        c.always_hide = child(
            p,
            "BUTTON",
            tr(T::SetAlwaysHide),
            check,
            0,
            (16, 156, 492, 20),
            0,
            body,
        );
        child(
            p,
            "STATIC",
            tr(T::MenuMinimizeHeader),
            0,
            0,
            (34, 187, 140, 18),
            0,
            body,
        );
        c.minimize = child(p, "COMBOBOX", "", combo, 0, (176, 183, 260, 120), 0, body);
        combo_fill(
            c.minimize,
            &[
                T::MenuMinimizeNormal,
                T::MenuMinimizeHide,
                T::MenuAskEachTime,
            ]
            .map(|t| tr(t).to_owned()),
        );
        child(
            p,
            "STATIC",
            tr(T::MenuCloseHeader),
            0,
            0,
            (34, 215, 140, 18),
            0,
            body,
        );
        c.close = child(p, "COMBOBOX", "", combo, 0, (176, 211, 260, 120), 0, body);
        combo_fill(
            c.close,
            &[T::MenuCloseExit, T::MenuCloseHide, T::MenuAskEachTime].map(|t| tr(t).to_owned()),
        );
        child(
            p,
            "STATIC",
            tr(T::SetUpdates),
            0,
            0,
            (16, 255, 150, 18),
            0,
            body,
        );
        c.updates = child(p, "COMBOBOX", "", combo, 0, (176, 251, 332, 160), 0, body);
        combo_fill(
            c.updates,
            &[T::UpdNever, T::UpdAsk, T::UpdDownload, T::UpdAlways].map(|t| tr(t).to_owned()),
        );
        child(
            p,
            "STATIC",
            tr(T::SetUpdatesNote),
            0,
            0,
            (16, 282, 492, 36),
            0,
            body,
        );

        fx::create(&mut child, &mut c.fx, body, bold);
        set_text(c.profile_note, &trf(T::SetProfileNote, &[&name]));
        set_text(c.colors_note, &trf(T::SetColorsNote, &[&name]));
        set_text(c.general_note, tr(T::SetGeneralNote));
        SetTimer(hwnd, TIMER_INFO, 500, None);
        STATE.with(|st| {
            *st.borrow_mut() = Some(State {
                ctl: c,
                pages,
                page: 0,
                brushes: [(null_mut(), 0); 3],
                fonts: [body, bold],
                opacity_items: opacity_items(cfg_opacity),
                precision_text: String::new(),
                done: false,
                after: After::Nothing,
            })
        });
        Some(hwnd)
    }
}

fn show_page(page: usize) {
    let Some((c, pages)) = with_state(|s| {
        s.page = page;
        (s.ctl, s.pages.clone())
    }) else {
        return;
    };
    for (i, &t) in c.tabs.iter().enumerate() {
        set_check(t, i == page);
    }
    // SAFETY: controles propios.
    unsafe {
        for (h, p) in pages {
            ShowWindow(h, if p == page { SW_SHOWNA } else { SW_HIDE });
        }
    }
    update_precision(true);
}

/// Datos de la aplicación que muestra la ventana (leídos de una vez, sin préstamo pendiente).
struct Current {
    cfg: Config,
    hotkey: String,
    hotkey_ok: bool,
    settings: crate::settings::Settings,
    name: String,
    assets: PathBuf,
}

/// Vuelve a leer el estado real y lo pone en todos los controles.
fn refresh() {
    let Some(c) = ctl() else { return };
    let Some(snap) = with_app(|app| Current {
        cfg: app.config.clone(),
        hotkey: app.hotkey_label.clone(),
        hotkey_ok: app.hotkey_ok,
        settings: crate::settings::load(&app.settings_path),
        name: app.active.name.clone(),
        assets: crate::assets::root_for(&app.presets_dir),
    }) else {
        return;
    };
    let cfg = &snap.cfg;
    let autostart = crate::startup::state();
    syncing(|| {
        // Este perfil.
        set_check(c.compact, cfg.compact);
        set_check(c.borderless, cfg.borderless);
        set_check(c.topmost, cfg.always_on_top);
        set_check(c.transparent, cfg.transparent_background);
        set_check(c.click_through, cfg.click_through);
        let items = opacity_items(cfg.opacity);
        let changed = with_state(|s| {
            let changed = s.opacity_items != items;
            s.opacity_items = items.clone();
            changed
        })
        .unwrap_or(false);
        if changed {
            combo_fill(
                c.opacity,
                &items.iter().map(|v| format!("{v} %")).collect::<Vec<_>>(),
            );
        }
        if let Some(i) = items.iter().position(|&v| v == cfg.opacity) {
            combo_set(c.opacity, i);
        }
        combo_set(
            c.scope,
            usize::from(cfg.stats_scope == crate::config::StatsScope::Shared),
        );
        combo_set(c.show, usize::from(cfg.show_session_stats));
        set_check(c.decimals_on, cfg.kps_display.decimals_enabled);
        combo_set(
            c.decimals,
            usize::from(
                cfg.kps_display
                    .decimals
                    .saturating_sub(crate::config::MIN_KPS_DECIMALS),
            ),
        );
        combo_set(
            c.autosave,
            match cfg.autosave.mode {
                AutosaveMode::Off => 0,
                AutosaveMode::Interval => 1,
                AutosaveMode::PerPress => 2,
            },
        );
        set_text(
            c.interval,
            &trf(
                T::SetInterval,
                &[&crate::config::format_interval(cfg.autosave.interval_ms)],
            ),
        );
        let hotkey = if snap.hotkey_ok {
            trf(T::SetHotkey, &[&snap.hotkey])
        } else {
            trf(T::SetHotkeyUnavailable, &[&snap.hotkey])
        };
        set_text(c.hotkey, &hotkey);

        // Colores: los campos que ya representan el color no se tocan (no se pierde lo que el
        // usuario está escribiendo, como «007» o «#f6a»).
        let colors = [cfg.background_color, cfg.text_color, cfg.accent_color];
        for (k, &rgb) in colors.iter().enumerate() {
            let rgb_fields = crate::color::from_channels(
                &window_text(c.r[k]),
                &window_text(c.g[k]),
                &window_text(c.b[k]),
            );
            if rgb_fields != Some(rgb) {
                let (r, g, b) = crate::color::split(rgb);
                set_text(c.r[k], &r.to_string());
                set_text(c.g[k], &g.to_string());
                set_text(c.b[k], &b.to_string());
            }
            if crate::color::parse_hex(&window_text(c.hex[k])) != Some(rgb) {
                set_text(c.hex[k], &crate::color::to_hex(rgb));
            }
            set_swatch(&c, k, rgb);
        }

        // General.
        let s = snap.settings;
        if let Some(i) = crate::i18n::Lang::ALL
            .iter()
            .position(|&l| l == crate::i18n::lang())
        {
            combo_set(c.language, i);
        }
        set_text(c.autostart, &autostart_text(&autostart));
        set_check(c.autostart, autostart.is_on());
        set_check(c.always_hide, s.always_hide);
        use crate::settings::{CloseAction, MinimizeAction, UpdateMode};
        if let Some(i) = MinimizeAction::ALL.iter().position(|&a| a == s.minimize) {
            combo_set(c.minimize, i);
        }
        if let Some(i) = CloseAction::ALL.iter().position(|&a| a == s.close) {
            combo_set(c.close, i);
        }
        // Mientras «Ocultar siempre» está activo, los dos botones solo ocultan.
        enable(c.minimize, !s.always_hide);
        enable(c.close, !s.always_hide);
        if let Some(i) = UpdateMode::ALL.iter().position(|&m| m == s.updates()) {
            combo_set(c.updates, i);
        }
        fx::refresh(&c.fx, cfg, &s, &snap.name, &snap.assets);
    });
    update_precision(true);
}

/// Pone el color de la muestra `k` (crea el pincel solo si el color cambió).
fn set_swatch(c: &Ctl, k: usize, rgb: u32) {
    let changed = with_state(|s| {
        let (old, color) = s.brushes[k];
        if !old.is_null() && color == rgb {
            return false;
        }
        // SAFETY: pincel nuevo propio; el anterior ya no lo usa nadie (se repinta a continuación).
        unsafe {
            s.brushes[k] = (CreateSolidBrush(render::colorref(rgb)), rgb);
            if !old.is_null() {
                DeleteObject(old);
            }
        }
        true
    })
    .unwrap_or(false);
    if changed {
        // SAFETY: control propio.
        unsafe { InvalidateRect(c.swatch[k], null(), 1) };
    }
}

/// Frecuencias medidas del KPS con decimales, bajo su casilla (solo en la página «Este perfil»).
fn update_precision(force: bool) {
    let Some((c, page)) = with_state(|s| (s.ctl, s.page)) else {
        return;
    };
    if page != 0 {
        return;
    }
    let Some(lines) = with_app(|app| app.precision_info()) else {
        return;
    };
    let text = lines.join("\n");
    let changed = with_state(|s| {
        let changed = force || s.precision_text != text;
        s.precision_text = text.clone();
        changed
    })
    .unwrap_or(false);
    if changed {
        set_text(c.precision, &text);
    }
}

/// Aplica un color escrito en la página «Colores» (si cambió) y actualiza su muestra.
fn apply_color(c: &Ctl, k: usize, rgb: u32) {
    let cmd = COLOR_CMDS[k];
    let notice = with_app(|app| (app.color(cmd) != rgb).then(|| app.set_color(cmd, rgb)))
        .flatten()
        .flatten();
    set_swatch(c, k, rgb);
    notify(c.hwnd, notice);
}

/// Un cambio en un campo de color: el campo HEX sigue a los RGB y al revés. Devuelve `false` si
/// el control no es de la página de colores.
fn color_event(c: &Ctl, src: HWND, code: u32) -> bool {
    for k in 0..3 {
        let channels = [c.r[k], c.g[k], c.b[k]];
        if channels.contains(&src) || src == c.hex[k] {
            match code {
                NOTE_CHANGE if src == c.hex[k] => {
                    if let Some(rgb) = crate::color::parse_hex(&window_text(src)) {
                        let (r, g, b) = crate::color::split(rgb);
                        syncing(|| {
                            set_text(c.r[k], &r.to_string());
                            set_text(c.g[k], &g.to_string());
                            set_text(c.b[k], &b.to_string());
                        });
                        apply_color(c, k, rgb);
                    }
                }
                NOTE_CHANGE => {
                    let [r, g, b] = channels.map(window_text);
                    if let Some(rgb) = crate::color::from_channels(&r, &g, &b) {
                        syncing(|| set_text(c.hex[k], &crate::color::to_hex(rgb)));
                        apply_color(c, k, rgb);
                    }
                }
                // Al salir de un campo con un valor incompleto, vuelve a mostrar el color real.
                NOTE_KILLFOCUS => refresh(),
                _ => {}
            }
            return true;
        }
        if src == c.default[k] && code == NOTE_CLICKED {
            apply_color(c, k, default_color(k));
            refresh();
            return true;
        }
    }
    false
}

fn close(after: After) {
    with_state(|s| {
        s.done = true;
        s.after = after;
    });
}

/// Un control cambió (`WM_COMMAND`). Cada opción usa la misma lógica que el menú.
fn on_command(src: HWND, code: u32) {
    if SYNCING.with(Cell::get) {
        return;
    }
    let Some(c) = ctl() else { return };
    if let Some(i) = c.tabs.iter().position(|&t| t == src) {
        if code == NOTE_CLICKED {
            show_page(i);
        }
        return;
    }
    if color_event(&c, src, code) {
        return;
    }
    let me = c.hwnd;
    match fx::on_command(&c.fx, me, src, code) {
        fx::Handled::No => {}
        fx::Handled::Yes(notice) => {
            notify(me, notice);
            refresh();
            return;
        }
        fx::Handled::Quiet => return,
        fx::Handled::BindReset => {
            close(After::BindResetHotkey);
            return;
        }
    }
    let command = |cmd: u32| with_app(|app| app.command(cmd)).flatten();
    let clicked = code == NOTE_CLICKED;
    let picked = if code == NOTE_SELCHANGE {
        combo_get(src)
    } else {
        None
    };
    let notice = match src {
        h if clicked && h == c.compact => command(CMD_COMPACT),
        h if clicked && h == c.borderless => command(CMD_BORDERLESS),
        h if clicked && h == c.topmost => command(CMD_TOPMOST),
        h if clicked && h == c.transparent => command(CMD_TRANSPARENT),
        h if clicked && h == c.click_through => command(CMD_CLICK_THROUGH),
        h if h == c.opacity => {
            let value = picked.and_then(|i| with_state(|s| s.opacity_items.get(i).copied()));
            match value.flatten() {
                Some(v) => with_app(|app| {
                    app.config.opacity = v;
                    app.apply_window_style();
                    app.persist()
                })
                .flatten(),
                None => return,
            }
        }
        h if h == c.scope => match picked {
            Some(0) => command(CMD_STATS_INDEPENDENT),
            Some(_) => command(CMD_STATS_SHARED),
            None => return,
        },
        h if h == c.show => match picked {
            Some(0) => command(CMD_SHOW_HISTORY),
            Some(_) => command(CMD_SHOW_SESSION),
            None => return,
        },
        h if clicked && h == c.decimals_on => command(CMD_KPS_DECIMALS),
        h if h == c.decimals => match picked {
            Some(i) => command(
                CMD_KPS_DECIMALS_BASE + u32::from(crate::config::MIN_KPS_DECIMALS) + i as u32,
            ),
            None => return,
        },
        h if h == c.autosave => match picked {
            Some(0) => command(CMD_AUTOSAVE_OFF),
            Some(1) => with_app(|app| {
                if app.config.autosave.mode == AutosaveMode::Interval {
                    return None;
                }
                app.config.autosave.mode = AutosaveMode::Interval;
                app.option_changed()
            })
            .flatten(),
            Some(_) => {
                // Mismo aviso que el menú; si se cancela, la lista vuelve al modo actual.
                let answer = win::ask(
                    me,
                    tr(T::PerPressWarning),
                    MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2,
                );
                if answer == IDOK {
                    with_app(|app| {
                        app.config.autosave.mode = AutosaveMode::PerPress;
                        app.option_changed()
                    })
                    .flatten()
                } else {
                    None
                }
            }
            None => return,
        },
        h if clicked && h == c.interval => {
            let Some(a) = with_app(|app| app.config.autosave) else {
                return;
            };
            match interval::ask(me, a.interval_ms, a.unit) {
                Some((ms, unit)) => with_app(|app| {
                    app.config.autosave.mode = AutosaveMode::Interval;
                    app.config.autosave.interval_ms = ms;
                    app.config.autosave.unit = unit;
                    app.option_changed()
                })
                .flatten(),
                None => None,
            }
        }
        h if clicked && h == c.hotkey_change => {
            close(After::BindHotkey);
            return;
        }
        h if clicked && h == c.reset => {
            let Some(name) = with_app(|app| app.active.name.clone()) else {
                return;
            };
            let answer = win::ask(
                me,
                &trf(T::SetResetConfirm, &[&name]),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            );
            if answer != IDYES {
                return;
            }
            command(CMD_RESET_CONFIG)
        }
        h if h == c.language => {
            let Some(lang) = picked.and_then(|i| crate::i18n::Lang::ALL.get(i).copied()) else {
                return;
            };
            if lang == crate::i18n::lang() {
                return;
            }
            let notice = with_app(|app| app.set_language(lang)).flatten();
            notify(me, notice);
            let page = with_state(|s| s.page).unwrap_or(0);
            close(After::Reopen(page));
            return;
        }
        h if clicked && h == c.autostart => with_app(|app| app.toggle_autostart()).flatten(),
        h if clicked && h == c.always_hide => command(CMD_ALWAYS_HIDE),
        h if h == c.minimize => match picked {
            Some(i) => command(CMD_MINIMIZE_BASE + i as u32),
            None => return,
        },
        h if h == c.close => match picked {
            Some(i) => command(CMD_CLOSE_BASE + i as u32),
            None => return,
        },
        h if h == c.updates => {
            let Some(mode) = picked.and_then(|i| crate::settings::UpdateMode::ALL.get(i).copied())
            else {
                return;
            };
            with_app(|app| {
                crate::settings::update(&app.settings_path, |s| s.update_mode = Some(mode))
                    .err()
                    .map(|e| trf(T::ErrSaveFailed, &[&app.settings_path.display(), &e]))
            })
            .flatten()
        }
        _ => return,
    };
    notify(me, notice);
    refresh();
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let (id, code) = (wparam & 0xFFFF, ((wparam >> 16) & 0xFFFF) as u32);
            if id == IDCLOSE_ && (lparam == 0 || code == NOTE_CLICKED) {
                close(After::Nothing);
            } else if lparam != 0 {
                on_command(lparam as HWND, code);
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let swatch = with_state(|s| {
                s.ctl
                    .swatch
                    .iter()
                    .position(|&h| h == lparam as HWND)
                    .map(|k| s.brushes[k].0)
            })
            .flatten();
            match swatch {
                Some(brush) if !brush.is_null() => brush as LRESULT,
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
        WM_TIMER if wparam == TIMER_INFO => {
            update_precision(false);
            0
        }
        WM_CLOSE => {
            close(After::Nothing);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_list_keeps_custom_values() {
        assert_eq!(opacity_items(80), OPACITY_STEPS.to_vec());
        let items = opacity_items(55);
        assert_eq!(items.len(), OPACITY_STEPS.len() + 1);
        assert!(items.contains(&55));
        assert!(items.windows(2).all(|w| w[0] > w[1]), "de mayor a menor");
    }

    #[test]
    fn color_defaults_match_the_profile_defaults() {
        let d = Config::default();
        assert_eq!(default_color(0), d.background_color);
        assert_eq!(default_color(1), d.text_color);
        assert_eq!(default_color(2), d.accent_color);
    }
}
